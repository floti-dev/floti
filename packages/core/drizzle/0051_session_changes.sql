CREATE TABLE `session_changes` (
	`backend` text NOT NULL,
	`conversation` text NOT NULL,
	`format` integer NOT NULL,
	`record` text,
	`length` integer NOT NULL,
	`modified` integer,
	`edits` text NOT NULL,
	PRIMARY KEY(`backend`, `conversation`)
);
