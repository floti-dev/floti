-- A message a client sends has no sender's row, and can be taken back before it is typed. SQLite drops a NOT NULL only by making the table again.
CREATE TABLE `__new_agent_messages` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`child_session_id` integer NOT NULL,
	`parent_session_id` integer,
	`peer` integer DEFAULT false NOT NULL,
	`text` text NOT NULL,
	`interrupt` integer DEFAULT false NOT NULL,
	`at` text DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) NOT NULL,
	`delivered_at` text,
	`dropped_at` text,
	`cancelled_at` text
);
--> statement-breakpoint
INSERT INTO `__new_agent_messages`("id", "child_session_id", "parent_session_id", "peer", "text", "interrupt", "at", "delivered_at", "dropped_at") SELECT "id", "child_session_id", "parent_session_id", "peer", "text", "interrupt", "at", "delivered_at", "dropped_at" FROM `agent_messages`;--> statement-breakpoint
DROP TABLE `agent_messages`;--> statement-breakpoint
ALTER TABLE `__new_agent_messages` RENAME TO `agent_messages`;--> statement-breakpoint
CREATE INDEX `agent_messages_child_idx` ON `agent_messages` (`child_session_id`,`delivered_at`,`dropped_at`);