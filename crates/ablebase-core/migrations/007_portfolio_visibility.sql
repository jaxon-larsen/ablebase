ALTER TABLE experience ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE education ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE project ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE skill ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE award ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE certification ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE class ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE publication ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE bullet ADD COLUMN exclude_from_portfolio INTEGER NOT NULL DEFAULT 0;

UPDATE experience SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE education SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE project SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE skill SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE award SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE certification SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE class SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE publication SET exclude_from_portfolio = 1 WHERE exclude != 0;
UPDATE bullet SET exclude_from_portfolio = 1 WHERE exclude != 0;

UPDATE meta SET value = '7' WHERE key = 'schema_version';
