-- Business modules get default Manager/Member/Viewer permissions when a workspace is
-- provisioned (Admin always gets every module). Replaces a hardcoded list in rbac.
ALTER TABLE modules ADD COLUMN business BOOLEAN NOT NULL DEFAULT false;
UPDATE modules SET business = true WHERE module_key IN ('items', 'files', 'jobs');
