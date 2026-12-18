import {Component} from '@angular/core';

import {Debounce} from './debounce';

// A decorator Curator does not know may depend on member order: the class is left as written.
@Component({selector: 'app-search', template: ''})
export class SearchComponent {
  @Debounce(300)
  search(term: string): void {
    this.query = term;
  }

  query = '';
}
