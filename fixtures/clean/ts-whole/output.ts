// Order helpers.
import { api } from '@/api';

export const load = (id: string) => api.get(`/orders/${id}`);
