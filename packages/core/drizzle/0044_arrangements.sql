CREATE TABLE `arrangements` (
	`owner` text NOT NULL,
	`host` text NOT NULL,
	`layout` text NOT NULL,
	`updated_at` text NOT NULL,
	PRIMARY KEY(`host`, `owner`)
);
