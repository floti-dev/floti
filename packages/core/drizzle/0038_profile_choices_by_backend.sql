-- A profile's model and effort are kept per backend. What a profile holds goes to its own backend, or to Claude Code where it names none.
ALTER TABLE `profiles` ADD `models` text DEFAULT '{}' NOT NULL;--> statement-breakpoint
ALTER TABLE `profiles` ADD `efforts` text DEFAULT '{}' NOT NULL;--> statement-breakpoint
UPDATE `profiles` SET `models` = json_object(COALESCE(NULLIF(trim(`backend`), ''), 'claude-code'), trim(`model`)) WHERE trim(COALESCE(`model`, '')) <> '';--> statement-breakpoint
UPDATE `profiles` SET `efforts` = json_object(COALESCE(NULLIF(trim(`backend`), ''), 'claude-code'), trim(`effort`)) WHERE trim(COALESCE(`effort`, '')) <> '';--> statement-breakpoint
ALTER TABLE `profiles` DROP COLUMN `model`;--> statement-breakpoint
ALTER TABLE `profiles` DROP COLUMN `effort`;
