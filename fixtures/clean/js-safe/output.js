import { useState } from 'react';
import analytics from './analytics';
import { a } from './letters';

export function useCount() {
  const [n, setN] = useState(a);
  return [n, setN];
}
