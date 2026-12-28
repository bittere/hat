import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef } from "react";
import { cn } from "@/lib/utils";

const MAX_RIPPLES = 8;
const RIPPLE_SECONDS = 2.5;
const IDLE_FRAME_MS = 1000 / 30;

const VERTEX_SHADER = `
attribute vec2 aPosition;
void main() {
	gl_Position = vec4(aPosition, 0.0, 1.0);
}`;

const FRAGMENT_SHADER = `
precision highp float;

uniform vec2 uSize;
uniform float uScale;
uniform float uTime;
uniform float uDark;
uniform vec3 uDrag;
uniform vec3 uCursor;
uniform vec3 uRipples[${MAX_RIPPLES}];

const float CELL = 7.0;

float hash(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}

float noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	return mix(
		mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x),
		mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x),
		u.y
	);
}

float bayer2(vec2 p) {
	p = floor(p);
	return fract(p.x / 2.0 + p.y * p.y * 0.75);
}

float bayer8(vec2 p) {
	return (bayer2(p * 0.25) * 0.25 + bayer2(p * 0.5)) * 0.25 + bayer2(p);
}

void main() {
	// Snap cells to whole device pixels so every dot is the same shape.
	float cellPx = max(floor(CELL * uScale + 0.5), 1.0);
	vec2 frag = vec2(gl_FragCoord.x, uSize.y * uScale - gl_FragCoord.y);
	vec2 cell = floor(frag / cellPx);
	vec2 pos = (cell + 0.5) * cellPx / uScale;
	float fromCenter = length(pos - uSize * 0.5);

	// Slow drifting clouds, warped by a second layer.
	vec2 p = pos / 190.0;
	float warp = noise(p * 0.8 + vec2(-uTime * 0.16, uTime * 0.1));
	float field = noise(p + warp * 1.6 + vec2(uTime * 0.2, uTime * 0.07));
	field = field * 0.7 + noise(p * 2.3 - uTime * 0.16) * 0.3;
	float level = smoothstep(0.3, 0.85, field) * 0.75;

	// Keep the area around the logo calm.
	level *= smoothstep(90.0, 260.0, fromCenter) * 0.85 + 0.15;

	// Glow under a dragged file.
	float dragDistance = length(pos - uDrag.xy);
	float drag = uDrag.z * exp(-dragDistance * dragDistance / 20000.0);
	level += drag * 0.7;

	// Soft light around the cursor.
	float cursorDistance = length(pos - uCursor.xy);
	float cursor = uCursor.z * exp(-cursorDistance * cursorDistance / 16000.0);
	level += cursor * 0.3;

	float ripple = 0.0;
	for (int i = 0; i < ${MAX_RIPPLES}; i++) {
		float age = uRipples[i].z;
		if (age >= 0.0) {
			float offset = (length(pos - uRipples[i].xy) - age * 480.0) / 42.0;
			ripple += exp(-offset * offset) * exp(-age * 1.5);
		}
	}
	level += ripple * 0.7;

	float on = smoothstep(0.0, 0.14, level - bayer8(cell) - 0.02);
	float radius = 1.35 * uScale * on;
	float dist = length(mod(frag, cellPx) - cellPx * 0.5);
	float dotMask = (1.0 - smoothstep(radius - 0.5, radius + 0.5, dist)) * on;

	// Dim at rest, lit up by whatever is nearby.
	float light = cursor * 0.4 + drag * 0.6 + min(ripple, 1.0) * 0.2;
	float strength = min(mix(0.09, 0.1, uDark) + light, 0.8);
	float alpha = dotMask * strength;
	gl_FragColor = vec4(vec3(mix(0.15, 0.96, uDark)) * alpha, alpha);
}`;

interface Ripple {
	x: number;
	y: number;
	start: number;
}

function createProgram(gl: WebGLRenderingContext) {
	const program = gl.createProgram();
	const sources = [
		[gl.VERTEX_SHADER, VERTEX_SHADER],
		[gl.FRAGMENT_SHADER, FRAGMENT_SHADER],
	] as const;
	for (const [type, source] of sources) {
		const shader = gl.createShader(type);
		if (!shader) return null;
		gl.shaderSource(shader, source);
		gl.compileShader(shader);
		gl.attachShader(program, shader);
		gl.deleteShader(shader);
	}
	gl.linkProgram(program);
	if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
		if (!gl.isContextLost()) {
			console.error("Dither background failed to link:", gl.getProgramInfoLog(program));
		}
		gl.deleteProgram(program);
		return null;
	}
	return program;
}

function startDither(canvas: HTMLCanvasElement) {
	const gl = canvas.getContext("webgl", { antialias: false, depth: false });
	if (!gl) return null;

	const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
	const root = document.documentElement;
	const drag = { x: 0, y: 0, strength: 0, target: 0 };
	const cursor = { x: 0, y: 0, targetX: 0, targetY: 0, strength: 0, target: 0 };
	const rippleData = new Float32Array(MAX_RIPPLES * 3);
	let ripples: Ripple[] = [];
	// Starting offset, so the first frame is already mid-drift.
	let time = 20;
	let lastFrame = 0;
	let frameId = 0;
	let requestedAt = 0;
	let program: WebGLProgram | null = null;
	let buffer: WebGLBuffer | null = null;
	let uniforms: Record<string, WebGLUniformLocation | null> = {};

	const init = () => {
		program = createProgram(gl);
		if (!program) return;
		buffer = gl.createBuffer();
		gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
		// One oversized triangle covers the whole canvas.
		gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
		const position = gl.getAttribLocation(program, "aPosition");
		gl.enableVertexAttribArray(position);
		gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
		// biome-ignore lint/correctness/useHookAtTopLevel: WebGL call, not a React hook
		gl.useProgram(program);
		uniforms = {};
		for (const name of ["uSize", "uScale", "uTime", "uDark", "uDrag", "uCursor", "uRipples"]) {
			uniforms[name] = gl.getUniformLocation(program, name);
		}
	};

	const draw = () => {
		if (!program || canvas.clientWidth === 0 || canvas.clientHeight === 0) return;
		const scale = window.devicePixelRatio || 1;
		const width = Math.round(canvas.clientWidth * scale);
		const height = Math.round(canvas.clientHeight * scale);
		if (canvas.width !== width || canvas.height !== height) {
			canvas.width = width;
			canvas.height = height;
		}
		for (let i = 0; i < MAX_RIPPLES; i++) {
			const ripple = ripples[i];
			rippleData.set(ripple ? [ripple.x, ripple.y, time - ripple.start] : [0, 0, -1], i * 3);
		}
		gl.viewport(0, 0, width, height);
		gl.uniform2f(uniforms.uSize, width / scale, height / scale);
		gl.uniform1f(uniforms.uScale, scale);
		gl.uniform1f(uniforms.uTime, time);
		gl.uniform1f(uniforms.uDark, root.classList.contains("dark") ? 1 : 0);
		gl.uniform3f(uniforms.uDrag, drag.x, drag.y, drag.strength);
		gl.uniform3f(uniforms.uCursor, cursor.x, cursor.y, cursor.strength);
		gl.uniform3fv(uniforms.uRipples, rippleData);
		gl.drawArrays(gl.TRIANGLES, 0, 3);
	};

	const isCursorSettling = () =>
		Math.abs(cursor.target - cursor.strength) > 0.01 ||
		Math.hypot(cursor.targetX - cursor.x, cursor.targetY - cursor.y) > 0.5;

	const isReacting = () =>
		isCursorSettling() || drag.target > 0 || drag.strength > 0.01 || ripples.length > 0;

	const frame = (now: number) => {
		frameId = 0;
		const elapsed = now - lastFrame;
		// The window was off screen mid-fade: finish it rather than play it on return.
		if (now - requestedAt > 500 && cursor.target === 0) cursor.strength = 0;
		if (isReacting() || elapsed >= IDLE_FRAME_MS - 2) {
			lastFrame = now;
			// Clamped so nothing jumps after a pause.
			const delta = Math.min(elapsed / 1000, 0.05);
			time += delta;
			const ease = 1 - Math.exp(-delta * 6);
			drag.strength += (drag.target - drag.strength) * ease;
			const follow = 1 - Math.exp(-delta * 14);
			cursor.x += (cursor.targetX - cursor.x) * follow;
			cursor.y += (cursor.targetY - cursor.y) * follow;
			cursor.strength += (cursor.target - cursor.strength) * ease;
			ripples = ripples.filter((ripple) => time - ripple.start < RIPPLE_SECONDS);
			draw();
		}
		wake();
	};

	// Animate only when someone can see it: the app spends most of its life in the background.
	const wake = () => {
		if (frameId || !program || reducedMotion.matches || document.hidden) return;
		if (document.hasFocus() || isReacting()) {
			requestedAt = performance.now();
			frameId = requestAnimationFrame(frame);
		}
	};

	const redraw = () => {
		draw();
		wake();
	};

	const toCanvas = (x: number, y: number) => {
		const rect = canvas.getBoundingClientRect();
		return { x: x - rect.left, y: y - rect.top };
	};

	const addRipple = (x: number, y: number) => {
		if (reducedMotion.matches) return;
		ripples = [...ripples, { x, y, start: time }].slice(-MAX_RIPPLES);
		wake();
	};

	const handlePointerMove = (event: PointerEvent) => {
		// A dragged file has its own light.
		if (reducedMotion.matches || drag.target > 0) return;
		const point = toCanvas(event.clientX, event.clientY);
		// Ignore events without movement, which could relight the spot after leaving.
		if (point.x === cursor.targetX && point.y === cursor.targetY) return;
		cursor.targetX = point.x;
		cursor.targetY = point.y;
		// Fade in where the cursor is instead of sliding over from its last position.
		if (cursor.strength < 0.01) Object.assign(cursor, point);
		cursor.target = 1;
		wake();
	};

	const handlePointerDown = (event: PointerEvent) => {
		// Dialogs render outside this container, so clicks in them don't ripple behind.
		if (!canvas.parentElement?.contains(event.target as Node)) return;
		const point = toCanvas(event.clientX, event.clientY);
		addRipple(point.x, point.y);
	};

	const fadeCursor = () => {
		cursor.target = 0;
		wake();
	};

	const handleMotionChange = () => {
		cancelAnimationFrame(frameId);
		frameId = 0;
		ripples = [];
		drag.strength = 0;
		cursor.strength = 0;
		cursor.target = 0;
		redraw();
	};

	const handleContextLost = (event: Event) => {
		event.preventDefault();
		cancelAnimationFrame(frameId);
		frameId = 0;
		program = null;
	};

	const handleContextRestored = () => {
		init();
		redraw();
	};

	const resizeObserver = new ResizeObserver(redraw);
	const themeObserver = new MutationObserver(redraw);
	init();
	resizeObserver.observe(canvas);
	themeObserver.observe(root, { attributes: true, attributeFilter: ["class"] });
	reducedMotion.addEventListener("change", handleMotionChange);
	canvas.addEventListener("webglcontextlost", handleContextLost);
	canvas.addEventListener("webglcontextrestored", handleContextRestored);
	window.addEventListener("focus", wake);
	window.addEventListener("blur", fadeCursor);
	window.addEventListener("pointermove", handlePointerMove);
	window.addEventListener("pointerdown", handlePointerDown);
	root.addEventListener("pointerleave", fadeCursor);
	document.addEventListener("visibilitychange", wake);
	redraw();

	return {
		dragOver(x: number, y: number) {
			Object.assign(drag, toCanvas(x, y), { target: 1 });
			fadeCursor();
		},
		dragEnd() {
			drag.target = 0;
			wake();
		},
		drop(x: number, y: number) {
			const point = toCanvas(x, y);
			drag.target = 0;
			addRipple(point.x, point.y);
		},
		destroy() {
			cancelAnimationFrame(frameId);
			resizeObserver.disconnect();
			themeObserver.disconnect();
			reducedMotion.removeEventListener("change", handleMotionChange);
			canvas.removeEventListener("webglcontextlost", handleContextLost);
			canvas.removeEventListener("webglcontextrestored", handleContextRestored);
			window.removeEventListener("focus", wake);
			window.removeEventListener("blur", fadeCursor);
			window.removeEventListener("pointermove", handlePointerMove);
			window.removeEventListener("pointerdown", handlePointerDown);
			root.removeEventListener("pointerleave", fadeCursor);
			document.removeEventListener("visibilitychange", wake);
			gl.deleteBuffer(buffer);
			gl.deleteProgram(program);
			program = null;
		},
	};
}

interface DitherBackgroundProps {
	className?: string;
}

export function DitherBackground({ className }: DitherBackgroundProps) {
	const canvasRef = useRef<HTMLCanvasElement>(null);

	useEffect(() => {
		if (!canvasRef.current) return;
		const dither = startDither(canvasRef.current);
		if (!dither) return;

		let active = true;
		const unlisten = getCurrentWindow().onDragDropEvent(({ payload }) => {
			if (!active) return;
			if (payload.type === "leave") {
				dither.dragEnd();
				return;
			}
			const { x, y } = payload.position.toLogical(window.devicePixelRatio);
			if (payload.type === "drop") dither.drop(x, y);
			else dither.dragOver(x, y);
		});

		return () => {
			active = false;
			unlisten.then((fn) => fn());
			dither.destroy();
		};
	}, []);

	return (
		<canvas
			ref={canvasRef}
			className={cn("pointer-events-none absolute inset-0 size-full", className)}
		/>
	);
}
