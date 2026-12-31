/**
 * Opening what a line of the map stands for from its label (#255): a label
 * next to the card at one end of its line isn't over the line where it's
 * clicked, so it opens it itself, as a click on the line does.
 */
import { createContext } from "svelte";

export const [getOpenLine, setOpenLine] = createContext<(line: string) => void>();
