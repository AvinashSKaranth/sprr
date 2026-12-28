-- Seed explicit default for workspace self-registration so missing rows can fail closed.
INSERT INTO app_settings (setting_key, setting_value)
VALUES ('allow_self_registration', 'true')
ON CONFLICT (setting_key) DO NOTHING;
