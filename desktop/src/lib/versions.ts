/** A version without the `v` of its tag: `1.36.0`. */
export const bare = (version: string): string => version.replace(/^v/, '')

/** A version still to come, as people speak of it: `1.37` for `v1.37.0`. A
 *  patch keeps its three numbers. */
export const spoken = (version: string): string => bare(version).replace(/^(\d+\.\d+)\.0$/, '$1')
