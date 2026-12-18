import { api } from '@/api';
import { registerThing } from './register';
import { type AlsoUnused } from './types2';

export const load = () => api.get('/');
