/** @jsx h */
import { h } from 'preact';
import React from 'react';
import { Foo } from './foo';
import { Linked } from './linked';
import { Kept } from './kept'; // curator-ignore
import { ReExported } from './re';
import { AsType } from './as-type';
import {
  First, // the first one
  Second,
} from './commented';

/**
 * Renders a box. See {@link Linked}.
 */
export function Box(): AsType {
  return <div>box</div>;
}

export { ReExported };
