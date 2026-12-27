CREATE TABLE `artifact_versions` (
	`artifact` text NOT NULL,
	`number` integer NOT NULL,
	`kind` text NOT NULL,
	`entry` text NOT NULL,
	`source` text NOT NULL,
	`files` text NOT NULL,
	`outline` text NOT NULL,
	`session_id` integer,
	`session_title` text,
	`backend` text NOT NULL,
	`made_at` text NOT NULL,
	`picture_type` text,
	`text` text NOT NULL,
	`picture` blob,
	PRIMARY KEY(`artifact`, `number`),
	FOREIGN KEY (`artifact`) REFERENCES `artifacts`(`id`) ON UPDATE no action ON DELETE cascade
);
--> statement-breakpoint
CREATE TABLE `artifacts` (
	`id` text PRIMARY KEY NOT NULL,
	`title` text NOT NULL,
	`summary` text DEFAULT '' NOT NULL,
	`version` integer NOT NULL,
	`created_at` text NOT NULL,
	`updated_at` text NOT NULL
);
