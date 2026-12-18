import { register } from './registry';

export function useThing() {
  return null;
}

const first = register('first');
const second = register('second');

console.log('loaded');

const AFTER_BARRIER = 1;
let counter = 0;
