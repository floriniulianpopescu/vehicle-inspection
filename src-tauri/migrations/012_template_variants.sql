-- Up to two more wordings for each text, so not every client gets the very same message. Each
-- message picks one of the filled-in wordings.
ALTER TABLE sms_templates ADD COLUMN Variant2 TEXT;
ALTER TABLE sms_templates ADD COLUMN Variant3 TEXT;
