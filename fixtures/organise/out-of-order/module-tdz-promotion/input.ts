export function describeLimit() {
  return `limit ${doubled}`;
}

const doubled = compute();

function compute() {
  return LIMIT * 2;
}

const LIMIT = 2;
