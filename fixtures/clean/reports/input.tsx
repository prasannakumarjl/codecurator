// eslint-disable-next-line react-hooks/exhaustive-deps
import { useEffect } from 'react';

export function Poller({ onTick, label }: { onTick: () => void; label: string }) {
  useEffect(() => {
    // @ts-ignore
    const id = setInterval(onTick, 30000);
    return () => clearInterval(id);
  }, []);
  return null;
}
