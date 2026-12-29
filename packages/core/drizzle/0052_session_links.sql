CREATE TABLE `session_links` (
	`thread` text NOT NULL,
	`plugin` text NOT NULL,
	`tab` text NOT NULL,
	`params` text NOT NULL,
	`title` text NOT NULL,
	`note` text,
	`text` text,
	`linked_at` integer NOT NULL,
	PRIMARY KEY(`thread`, `plugin`, `tab`, `params`)
);
--> statement-breakpoint
CREATE INDEX `session_links_page_idx` ON `session_links` (`plugin`,`tab`,`params`);--> statement-breakpoint
CREATE INDEX `session_links_linked_idx` ON `session_links` (`linked_at`);--> statement-breakpoint
CREATE TABLE `session_links_taken` (
	`thread` text NOT NULL,
	`plugin` text NOT NULL,
	`tab` text NOT NULL,
	`params` text NOT NULL,
	`until` integer NOT NULL,
	PRIMARY KEY(`thread`, `plugin`, `tab`, `params`)
);
