/**
 * Opening a connection's panel from its label (#255): a label next to the
 * card at one end of its line isn't over the line where it's clicked, so it
 * opens the connection itself, as a click on the line does.
 */
import { createContext } from "svelte";

export const [getOpenConnection, setOpenConnection] =
  createContext<(connection: string) => void>();
