CREATE TABLE `artifact_links` (
	`artifact` text NOT NULL,
	`reach` text NOT NULL,
	`id` text NOT NULL,
	`port` integer NOT NULL,
	`asked_by` text NOT NULL,
	`made_at` text NOT NULL,
	PRIMARY KEY(`artifact`, `reach`),
	FOREIGN KEY (`artifact`) REFERENCES `artifacts`(`id`) ON UPDATE no action ON DELETE cascade
);
--> statement-breakpoint
CREATE UNIQUE INDEX `artifact_links_id_idx` ON `artifact_links` (`id`);