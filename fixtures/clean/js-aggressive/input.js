import { useState, useMemo } from 'react';
import analytics from './analytics';
import { a, b } from './letters';

export function useCount() {
  const [n, setN] = useState(a);
  return [n, setN];
}
