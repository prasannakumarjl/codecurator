import debounce from 'lodash/debounce';

const names = new Set<string>();

export const fetchOne = async (id: string) => {
  names.add(id);
};

const debouncedFetch = debounce(fetchOne, 200);

const toLabel = (s: string) => s.toUpperCase();

const labels = ['a', 'b'].map(toLabel);

export const load = async (id: string) => fetchOne(id);
