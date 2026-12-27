-- A linked computer works with the person's ChatGPT plan or with their Claude plan, one at a time. Its column `chatgpt`
-- is how that plan stands now, whichever it is: it was named before there were two.

ALTER TABLE ai_computers
  ADD COLUMN plan text NOT NULL DEFAULT 'chatgpt' CHECK (plan IN ('chatgpt', 'claude'));
