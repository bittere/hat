import { cn } from "@/lib/utils";
import { Badge } from "./badge";
import { Switch } from "./switch";

interface SettingsSwitchProps {
	checked: boolean;
	onCheckedChange: (checked: boolean) => void;
	title: string;
	badge?: string;
	description?: string;
	disabled?: boolean;
	className?: string;
}

export function SettingsSwitch({
	checked,
	onCheckedChange,
	title,
	badge,
	description,
	disabled,
	className,
}: SettingsSwitchProps) {
	return (
		<label
			className={cn(
				"flex cursor-pointer select-none items-center justify-between gap-4 py-2",
				disabled && "cursor-not-allowed opacity-60",
				className
			)}
		>
			<div className="flex min-w-0 flex-col gap-0.5">
				<span className="flex items-center gap-2 font-medium text-foreground text-sm leading-tight">
					{title}
					{badge && (
						<Badge variant="warning" size="sm">
							{badge}
						</Badge>
					)}
				</span>
				{description && (
					<span className="text-muted-foreground text-xs leading-normal">{description}</span>
				)}
			</div>
			<Switch
				checked={checked}
				onCheckedChange={onCheckedChange}
				disabled={disabled}
				className="shrink-0"
			/>
		</label>
	);
}
