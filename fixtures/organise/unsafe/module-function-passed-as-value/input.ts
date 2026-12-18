import debounce from 'lodash/debounce';

export const load = async (id: string) => fetchOne(id);

const names = new Set<string>();

export const fetchOne = async (id: string) => {
  names.add(id);
};

const debouncedFetch = debounce(fetchOne, 200);

const labels = ['a', 'b'].map(toLabel);

const toLabel = (s: string) => s.toUpperCase();
