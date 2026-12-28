import { MagnifierZoomInLinear, MagnifierZoomOutLinear } from "@solar-icons/react-perf";
import { type PointerEvent, useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";

const MAX_ZOOM = 16;
const BUTTON_ZOOM_STEP = 1.5;
/** How close to the divider, in pixels, a drag has to start to move it while zoomed in */
const DIVIDER_GRAB_DISTANCE = 20;

/** `x` and `y` are offsets as a fraction of the view, so they stay valid when it is resized */
interface View {
	zoom: number;
	x: number;
	y: number;
}

const INITIAL_VIEW: View = { zoom: 1, x: 0, y: 0 };

function clamp(value: number, min: number, max: number) {
	return Math.min(Math.max(value, min), max);
}

/** Zoom by a factor while keeping the given point of the view (0-1) in place */
function zoomAt(view: View, factor: number, pointX: number, pointY: number): View {
	const zoom = clamp(view.zoom * factor, 1, MAX_ZOOM);
	const ratio = zoom / view.zoom;
	return {
		zoom,
		x: clamp(pointX - (pointX - view.x) * ratio, 1 - zoom, 0),
		y: clamp(pointY - (pointY - view.y) * ratio, 1 - zoom, 0),
	};
}

interface ImageComparisonProps {
	originalSrc: string;
	compressedSrc: string | null;
	processing: boolean;
}

export function ImageComparison({ originalSrc, compressedSrc, processing }: ImageComparisonProps) {
	const [divider, setDivider] = useState(50);
	const [view, setView] = useState(INITIAL_VIEW);
	const [dragging, setDragging] = useState<"divider" | "pan" | null>(null);
	const containerRef = useRef<HTMLDivElement>(null);
	const zoomed = view.zoom > 1;

	// React's wheel listeners are passive, so they can't stop the page from scrolling
	useEffect(() => {
		const container = containerRef.current;
		if (!container) return;
		const handleWheel = (event: WheelEvent) => {
			event.preventDefault();
			const rect = container.getBoundingClientRect();
			// Mice may report lines instead of pixels
			const delta = clamp(event.deltaMode === 0 ? event.deltaY : event.deltaY * 33, -200, 200);
			const pointX = (event.clientX - rect.left) / rect.width;
			const pointY = (event.clientY - rect.top) / rect.height;
			setView((prev) => zoomAt(prev, Math.exp(-delta * 0.002), pointX, pointY));
		};
		container.addEventListener("wheel", handleWheel, { passive: false });
		return () => container.removeEventListener("wheel", handleWheel);
	}, []);

	const moveDivider = useCallback((event: PointerEvent<HTMLDivElement>) => {
		const rect = event.currentTarget.getBoundingClientRect();
		setDivider(clamp(((event.clientX - rect.left) / rect.width) * 100, 0, 100));
	}, []);

	const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
		if (event.button !== 0) return;
		event.currentTarget.setPointerCapture(event.pointerId);
		const rect = event.currentTarget.getBoundingClientRect();
		const dividerX = rect.left + (rect.width * divider) / 100;
		if (zoomed && Math.abs(event.clientX - dividerX) > DIVIDER_GRAB_DISTANCE) {
			setDragging("pan");
		} else {
			setDragging("divider");
			moveDivider(event);
		}
	};

	const handlePointerMove = (event: PointerEvent<HTMLDivElement>) => {
		if (dragging === "divider") {
			moveDivider(event);
		} else if (dragging === "pan") {
			const rect = event.currentTarget.getBoundingClientRect();
			const deltaX = event.movementX / rect.width;
			const deltaY = event.movementY / rect.height;
			setView((prev) => ({
				...prev,
				x: clamp(prev.x + deltaX, 1 - prev.zoom, 0),
				y: clamp(prev.y + deltaY, 1 - prev.zoom, 0),
			}));
		}
	};

	const stopDragging = () => setDragging(null);

	const zoomBy = (factor: number) => setView((prev) => zoomAt(prev, factor, 0.5, 0.5));

	const imageStyle = {
		transform: `translate(${view.x * 100}%, ${view.y * 100}%) scale(${view.zoom})`,
		transformOrigin: "0 0",
	};
	const panCursor = dragging === "pan" ? "cursor-grabbing" : "cursor-grab";

	return (
		<div
			ref={containerRef}
			className="relative min-h-0 flex-1 select-none overflow-hidden rounded-xl border bg-muted has-[input:focus-visible]:ring-2 has-[input:focus-visible]:ring-ring"
		>
			{compressedSrc && (
				<img
					src={compressedSrc}
					alt="Compressed preview"
					className="absolute inset-0 size-full object-contain"
					style={imageStyle}
				/>
			)}
			{/* Clip a wrapper instead of the image, so that zooming doesn't move the divider */}
			<div
				className="absolute inset-0 overflow-hidden"
				style={{ clipPath: `inset(0 ${100 - divider}% 0 0)` }}
			>
				<img
					src={originalSrc}
					alt="Original"
					className="absolute inset-0 size-full object-contain"
					style={imageStyle}
				/>
			</div>
			<input
				type="range"
				aria-label="Before and after comparison"
				min={0}
				max={100}
				value={divider}
				onChange={(event) => setDivider(Number(event.target.value))}
				className="pointer-events-none absolute inset-0 size-full opacity-0"
			/>
			<div
				className={`absolute inset-0 touch-none ${
					zoomed && dragging !== "divider" ? panCursor : "cursor-ew-resize"
				}`}
				onPointerDown={handlePointerDown}
				onPointerMove={handlePointerMove}
				onPointerUp={stopDragging}
				onPointerCancel={stopDragging}
			>
				<div
					className="absolute inset-y-0 w-0.5 cursor-ew-resize bg-white shadow-md"
					style={{ left: `${divider}%` }}
				>
					<div className="-translate-1/2 absolute top-1/2 left-1/2 flex size-8 items-center justify-center rounded-full bg-white font-bold text-neutral-700 shadow">
						↔
					</div>
				</div>
			</div>
			<div className="pointer-events-none absolute top-3 left-3 rounded-md bg-black/60 px-2 py-1 text-white text-xs">
				Original
			</div>
			<div className="pointer-events-none absolute top-3 right-3 rounded-md bg-black/60 px-2 py-1 text-white text-xs">
				Compressed
			</div>
			{processing && (
				<div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-background/30">
					<Spinner className="size-6" />
				</div>
			)}
			<div className="absolute right-3 bottom-3 flex items-center gap-1">
				<Button
					variant="outline"
					size="icon-sm"
					aria-label="Zoom out"
					onClick={() => zoomBy(1 / BUTTON_ZOOM_STEP)}
					disabled={!zoomed}
				>
					<MagnifierZoomOutLinear />
				</Button>
				<Button
					variant="outline"
					size="sm"
					aria-label="Reset zoom"
					title="Reset zoom"
					className="w-14 tabular-nums"
					onClick={() => setView(INITIAL_VIEW)}
				>
					{Math.round(view.zoom * 100)}%
				</Button>
				<Button
					variant="outline"
					size="icon-sm"
					aria-label="Zoom in"
					onClick={() => zoomBy(BUTTON_ZOOM_STEP)}
					disabled={view.zoom >= MAX_ZOOM}
				>
					<MagnifierZoomInLinear />
				</Button>
			</div>
		</div>
	);
}
