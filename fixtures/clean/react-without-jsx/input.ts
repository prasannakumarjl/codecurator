import React, { useState } from 'react';

export function useFlag() {
  return useState(false);
}
