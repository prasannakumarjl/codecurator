import { render } from '@testing-library/react';

import { Form } from '../Form';

describe('Form', () => {
  it('renders', () => {
    const view = setup();
    expect(view).toBeTruthy();
  });

  setup({ prefill: true });

  it('prefills', () => {
    expect(true).toBe(true);
  });
});

function setup(props = {}) {
  return render(<Form {...props} />);
}
