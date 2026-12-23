ALTER TABLE `agent_messages` ADD `once` text;--> statement-breakpoint
CREATE UNIQUE INDEX `agent_messages_once_idx` ON `agent_messages` (`child_session_id`,`once`);