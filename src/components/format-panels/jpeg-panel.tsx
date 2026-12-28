import { DangerTriangleLinear } from "@solar-icons/react-perf";
import { FormatQualitySlider } from "@/components/format-quality-slider";
import { OptionSelect } from "@/components/option-select";
import { SettingsSwitch } from "@/components/ui/settings-switch";
import { JPEG_QUANT_TABLE_OPTIONS, SUBSAMPLE_OPTIONS } from "@/lib/format-option-constants";
import type { JpegConfig } from "@/lib/types";

interface JpegPanelProps {
	config: JpegConfig;
	onQualityChange: (value: number) => void;
	onFieldChange: (field: string, value: unknown) => void;
}

export function JpegPanel({ config, onQualityChange, onFieldChange }: JpegPanelProps) {
	return (
		<div className="space-y-3 pr-8">
			<FormatQualitySlider label="Quality" value={config.quality} onValueChange={onQualityChange} />
			<SettingsSwitch
				checked={config.optimize_coding}
				onCheckedChange={(val) => onFieldChange("optimize_coding", val)}
				title="Optimize Coding"
				description="Use optimal Huffman coding tables for smaller files."
			/>
			<SettingsSwitch
				checked={config.interlace}
				onCheckedChange={(val) => onFieldChange("interlace", val)}
				title="Progressive (Interlace)"
				description="Write progressive JPEG for smaller files and faster perceived loading."
			/>
			{config.interlace && (
				<SettingsSwitch
					checked={config.optimize_scans}
					onCheckedChange={(val) => onFieldChange("optimize_scans", val)}
					title="Optimize Scans"
					description="Find the smallest way to split the progressive scans. Slower."
				/>
			)}
			<OptionSelect
				label="Quantization Table"
				description="Decides which detail is discarded first."
				value={config.quant_table > 0 ? String(config.quant_table) : null}
				onValueChange={(val) => onFieldChange("quant_table", val ? Number(val) : 0)}
				options={JPEG_QUANT_TABLE_OPTIONS}
				placeholder="Standard (Annex K)"
			/>
			<OptionSelect
				label="Chroma Subsampling"
				description="Control color channel downsampling."
				value={config.subsample_mode}
				onValueChange={(val) => onFieldChange("subsample_mode", val)}
				options={SUBSAMPLE_OPTIONS}
				placeholder="Auto"
			/>
			<SettingsSwitch
				checked={config.trellis_quant}
				onCheckedChange={(val) => onFieldChange("trellis_quant", val)}
				title="Trellis Quantization"
				description="Better compression at the cost of speed."
			/>
			<SettingsSwitch
				checked={config.overshoot_deringing}
				onCheckedChange={(val) => onFieldChange("overshoot_deringing", val)}
				title="Overshoot Deringing"
				description="Reduce ringing artifacts."
			/>
			<SettingsSwitch
				checked={config.quantize}
				onCheckedChange={(val) => onFieldChange("quantize", val)}
				title="Quantize Colors"
				description="Reduce color palette for better compression. Colors are reduced then re-encoded."
			/>
			{config.quantize && (
				<>
					<div className="flex items-start gap-2 rounded-md border border-warning/30 bg-warning/8 px-3 py-2 text-warning-foreground text-xs">
						<DangerTriangleLinear className="mt-0.5 size-4 shrink-0" />
						<span>
							Quantization is usually slower and produces larger file sizes for JPEG. It's
							recommended to keep this disabled for JPEG.
						</span>
					</div>
					<FormatQualitySlider
						label="Max Colors"
						value={config.colors}
						onValueChange={(val) => onFieldChange("colors", val)}
						min={2}
						max={256}
					/>
				</>
			)}
		</div>
	);
}
