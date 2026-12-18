export function SaveButton({ onSave }: { onSave: () => Promise<void> }) {
  const handlePress = usePreventDoubleTap(useCallback(async () => {
    setSaving(true);
    await onSave();
    setSaving(false);
  }, [onSave]));
  const onLongPress = useStableHandler(() => setHint(true));
  const [saving, setSaving] = useState(false);
  const [hint, setHint] = useState(false);
  const theme = useAppTheme();
  const cart = useCartStore((s) => s.items);

  return <Button busy={saving} hint={hint} color={theme.primary} count={cart.length} onPress={handlePress} onLongPress={onLongPress} />;
}
