import { useState } from 'react';
import { a } from './letters';

export function useCount() {
  const [n, setN] = useState(a);
  return [n, setN];
}
