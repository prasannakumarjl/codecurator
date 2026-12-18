import { api, unusedA } from '@/api';
import { registerThing } from './register';
import type { Unused } from './types';
import { type AlsoUnused } from './types2';

export const load = () => api.get('/');
