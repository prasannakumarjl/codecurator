export function SaveButton({ onSave }: { onSave: () => Promise<void> }) {
  const theme = useTheme();

  const [saving, setSaving] = useState(false);
  const [hint, setHint] = useState(false);

  const handlePress = usePreventDoubleTap(useCallback(async () => {
    setSaving(true);
    await onSave();
    setSaving(false);
  }, [onSave]));
  const onLongPress = useDebouncedCallback(() => setHint(true), 300);

  return <Button busy={saving} hint={hint} color={theme.primary} onPress={handlePress} onLongPress={onLongPress} />;
}
