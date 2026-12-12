/** @param {unknown} error */
export function errorMessage(error, fallback = 'The Garden could not complete this request.') {
  return error instanceof Error && error.message || fallback;
}

/** @param {unknown} error @param {...string} codes */
export function hasErrorCode(error, ...codes) {
  return typeof error === 'object' && error !== null && 'code' in error &&
    typeof error.code === 'string' && codes.includes(error.code);
}

/** @param {unknown} error @param {...number} statuses */
export function hasStatus(error, ...statuses) {
  return typeof error === 'object' && error !== null && 'status' in error &&
    typeof error.status === 'number' && statuses.includes(error.status);
}
