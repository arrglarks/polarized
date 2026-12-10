/**
 * The installation's EOL threshold, in minutes, handed from the map to its
 * lines (#93). A getter, so a change in Settings reaches every line label
 * without laying the map out again.
 */
import { createContext } from "svelte";

export const [useEolThreshold, provideEolThreshold] =
  createContext<() => number>();
