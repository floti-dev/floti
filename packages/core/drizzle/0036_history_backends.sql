ALTER TABLE `history_index` ADD `backend` text DEFAULT 'claude-code' NOT NULL;--> statement-breakpoint
ALTER TABLE `history_prompts` ADD `backend` text DEFAULT 'claude-code' NOT NULL;--> statement-breakpoint
ALTER TABLE `history_sessions` ADD `backend` text DEFAULT 'claude-code' NOT NULL;--> statement-breakpoint
ALTER TABLE `transcript_index` ADD `backend` text DEFAULT 'claude-code' NOT NULL;