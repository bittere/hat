import { FormatQualitySlider } from "@/components/format-quality-slider";
import { OptionSelect } from "@/components/option-select";
import { SettingsSwitch } from "@/components/ui/settings-switch";
import { WEBP_PRESET_OPTIONS } from "@/lib/format-option-constants";
import type { WebpConfig } from "@/lib/types";

interface WebpPanelProps {
	config: WebpConfig;
	onQualityChange: (value: number) => void;
	onFieldChange: (field: string, value: unknown) => void;
}

export function WebpPanel({ config, onQualityChange, onFieldChange }: WebpPanelProps) {
	return (
		<div className="space-y-3 pr-8">
			<FormatQualitySlider label="Quality" value={config.quality} onValueChange={onQualityChange} />
			<FormatQualitySlider
				label="Effort"
				value={config.effort}
				onValueChange={(val) => onFieldChange("effort", val)}
				min={0}
				max={6}
			/>
			<OptionSelect
				label="Preset"
				description="Tune lossy compression for a type of image."
				value={config.preset}
				onValueChange={(val) => onFieldChange("preset", val)}
				options={WEBP_PRESET_OPTIONS}
			/>
			<SettingsSwitch
				checked={config.lossless}
				onCheckedChange={(val) => onFieldChange("lossless", val)}
				title="Lossless"
				description="Encode lossless WebP. Quality slider is ignored in lossless mode."
			/>
			<SettingsSwitch
				checked={config.near_lossless}
				onCheckedChange={(val) => onFieldChange("near_lossless", val)}
				title="Near Lossless"
				description="Near-lossless preprocessing for better compression with minimal quality loss."
			/>
			<SettingsSwitch
				checked={config.smart_subsample}
				onCheckedChange={(val) => onFieldChange("smart_subsample", val)}
				title="Smart Subsampling"
				description="Higher quality chroma subsampling."
			/>
			<SettingsSwitch
				checked={config.smart_deblock}
				onCheckedChange={(val) => onFieldChange("smart_deblock", val)}
				title="Smart Deblocking"
				description="Cleaner low-contrast edges, but much slower to encode."
			/>
			<FormatQualitySlider
				label="Alpha Quality"
				value={config.alpha_q}
				onValueChange={(val) => onFieldChange("alpha_q", val)}
				min={1}
				max={100}
			/>
			<SettingsSwitch
				checked={config.quantize}
				onCheckedChange={(val) => onFieldChange("quantize", val)}
				title="Quantize Colors"
				description="Reduce color palette for better compression. Colors are reduced then re-encoded."
			/>
			{config.quantize && (
				<FormatQualitySlider
					label="Max Colors"
					value={config.colors}
					onValueChange={(val) => onFieldChange("colors", val)}
					min={2}
					max={256}
				/>
			)}
		</div>
	);
}
