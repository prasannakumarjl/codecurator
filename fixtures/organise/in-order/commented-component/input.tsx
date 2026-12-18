import React, { useEffect, useState } from 'react';
import { Text } from 'react-native';

/**
 * Shows a countdown for the current order.
 */
export function Countdown({ seconds }: { seconds: number }) {
  // remaining time, ticks every second
  const [left, setLeft] = useState(seconds); // starts full

  /* derived */
  const done = left <= 0;

  // WARN: must clear the interval, otherwise it keeps running after unmount
  useEffect(() => {
    const id = setInterval(() => setLeft((s) => s - 1), 1000);
    return () => clearInterval(id);
  }, []);

  return <Text>{done ? 'Ready' : left}</Text>;
}
