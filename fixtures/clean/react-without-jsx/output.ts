import { useState } from 'react';

export function useFlag() {
  return useState(false);
}
