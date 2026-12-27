CREATE TABLE `groups` (
	`id` text PRIMARY KEY NOT NULL,
	`name` text NOT NULL,
	`position` integer NOT NULL,
	`created_at` text DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) NOT NULL
);
--> statement-breakpoint
CREATE TABLE `panels` (
	`id` integer PRIMARY KEY AUTOINCREMENT NOT NULL,
	`owner_kind` text NOT NULL,
	`owner` text NOT NULL,
	`kind` text NOT NULL,
	`ref` text NOT NULL,
	`maker` text,
	`kept` integer DEFAULT false NOT NULL,
	`position` integer NOT NULL,
	`opened_at` text DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) NOT NULL
);
--> statement-breakpoint
CREATE UNIQUE INDEX `panels_shown_idx` ON `panels` (`owner_kind`,`owner`,`kind`,`ref`);--> statement-breakpoint
ALTER TABLE `sessions` ADD `thread` text;--> statement-breakpoint
CREATE INDEX `sessions_thread_idx` ON `sessions` (`thread`);--> statement-breakpoint
-- Every row a session's work went on in gets one lasting id: those joined by a
-- conversation either was in, however many rows apart. A command has none.
CREATE TABLE `__in_conversation` (`conversation` text NOT NULL, `session` integer NOT NULL, PRIMARY KEY(`conversation`, `session`)) WITHOUT ROWID;--> statement-breakpoint
INSERT INTO `__in_conversation`
SELECT `claude_session_id`, `id` FROM `sessions` WHERE `claude_session_id` IS NOT NULL AND trim(coalesce(`command`, '')) = ''
UNION
SELECT `last_claude_session_id`, `id` FROM `sessions` WHERE `last_claude_session_id` IS NOT NULL AND trim(coalesce(`command`, '')) = '';--> statement-breakpoint
CREATE INDEX `__in_conversation_session` ON `__in_conversation` (`session`);--> statement-breakpoint
CREATE TABLE `__same_work` (`session` integer PRIMARY KEY NOT NULL, `first` integer NOT NULL);--> statement-breakpoint
INSERT INTO `__same_work`
WITH RECURSIVE `reached`(`conversation`, `other`) AS (
  SELECT DISTINCT `conversation`, `conversation` FROM `__in_conversation`
  UNION
  SELECT r.`conversation`, there.`conversation` FROM `reached` r
    JOIN `__in_conversation` here ON here.`conversation` = r.`other`
    JOIN `__in_conversation` there ON there.`session` = here.`session`
), `began`(`conversation`, `first`) AS (
  SELECT r.`conversation`, min(there.`session`) FROM `reached` r
    JOIN `__in_conversation` there ON there.`conversation` = r.`other`
    GROUP BY r.`conversation`
)
SELECT mine.`session`, min(b.`first`) FROM `__in_conversation` mine
  JOIN `began` b ON b.`conversation` = mine.`conversation` GROUP BY mine.`session`;--> statement-breakpoint
UPDATE `sessions` SET `thread` = lower(hex(randomblob(8))) WHERE trim(coalesce(`command`, '')) = '';--> statement-breakpoint
UPDATE `sessions` SET `thread` = (
  SELECT started.`thread` FROM `__same_work` w JOIN `sessions` started ON started.`id` = w.`first` WHERE w.`session` = `sessions`.`id`
) WHERE `id` IN (SELECT `session` FROM `__same_work` WHERE `first` <> `session`);--> statement-breakpoint
-- Of those that run at once in it, the newest goes on with the id.
UPDATE `sessions` SET `thread` = lower(hex(randomblob(8))) WHERE `status` = 'running' AND EXISTS (
  SELECT 1 FROM `sessions` later WHERE later.`thread` = `sessions`.`thread` AND later.`status` = 'running' AND later.`id` > `sessions`.`id`
);--> statement-breakpoint
DROP TABLE `__same_work`;--> statement-breakpoint
DROP TABLE `__in_conversation`;
