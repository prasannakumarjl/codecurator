import { register } from './registry';

const first = register('first');
const second = register('second');

export function useThing() {
  return null;
}

console.log('loaded');

const AFTER_BARRIER = 1;
let counter = 0;
