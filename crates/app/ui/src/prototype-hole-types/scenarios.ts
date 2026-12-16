// PROTOTYPE (#251), throwaway. Hand-written cases, not computed: the rules
// come from #250, the hole type data is illustrative (sizes not checked).

/** Where a value comes from. */
export type Source =
  | "entered" // a member typed the hole type
  | "inferred" // the only value every possible pair agrees on
  | "hand" // class or size set by hand
  | "hole" // given by the entered hole type
  | "system"; // the known far system's class (after a jump or claim)

export type Fact = { value: string; source: Source } | null;

export type Candidate = {
  type: string;
  /** Class it leads to; for a K162, the class of its far end if known. */
  to: string;
  size: string;
  /** Ranked first: a static of this end's system, or a K162 whose far end
   * could be a static of the known far system. */
  static: boolean;
  /** Why it is ranked first, for a K162. */
  why?: string;
};

export type Warning = {
  kind: "none-left" | "overridden";
  field: "type" | "class" | "size";
  text: string;
};

export type End = {
  /** The system this wormhole is in. */
  system: string;
  sig: string | null;
  type: Fact;
  /** The class of the far end. */
  leadsTo: Fact;
  size: Fact;
  /** What a member set by hand, kept even when something overrides it. */
  handClass: string | null;
  handSize: string | null;
  /** Possible hole types, ranked. Empty when a type is entered. */
  possible: Candidate[];
  warnings: Warning[];
};

export type Scenario = {
  id: string;
  title: string;
  story: string;
  kind: "unclaimed" | "connection";
  home: { name: string; class: string; statics: string[] };
  /** The wormhole in the home system. */
  here: End;
  /** Connection: the far wormhole. Unclaimed: the hole at the unknown
   * system's end (only its type and size matter). */
  far: End | null;
  farSystem: { name: string; class: string } | null;
};

const HOME = { name: "J105443", class: "C3", statics: ["U210"] };

const c = (type: string, to: string, size: string, isStatic = false, why?: string): Candidate => ({
  type,
  to,
  size,
  static: isStatic,
  why,
});

/** Everything that can sit in a C3 with a U210 static, unknown far end. */
const C3_ALL: Candidate[] = [
  c("U210", "LS", "L", true),
  c("K162", "?", "?"),
  c("D845", "HS", "L"),
  c("J377", "LS", "L"),
  c("J492", "LS", "L"),
  c("K346", "NS", "L"),
  c("V301", "C1", "M"),
  c("I182", "C2", "L"),
  c("N968", "C3", "L"),
  c("T405", "C4", "L"),
  c("N770", "C5", "L"),
  c("A982", "C6", "L"),
  c("F135", "Thera", "M"),
  c("F216", "Pochven", "L"),
  c("E004", "C1", "S"),
  c("L005", "C2", "S"),
  c("Z006", "C3", "S"),
  c("M001", "C4", "S"),
  c("C008", "C5", "S"),
  c("G008", "C6", "S"),
  c("Q003", "NS", "S"),
  c("A009", "C13", "S"),
];

const end = (e: Partial<End> & { system: string }): End => ({
  sig: null,
  type: null,
  leadsTo: null,
  size: null,
  handClass: null,
  handSize: null,
  possible: [],
  warnings: [],
  ...e,
});

export const SCENARIOS: Scenario[] = [
  {
    id: "1",
    title: "Nothing known",
    story: "A fresh wormhole sig in a C3 with a U210 static. Every type a C3 can hold is possible; the static ranks first.",
    kind: "unclaimed",
    home: HOME,
    here: end({ system: HOME.name, sig: "ABC-123", possible: C3_ALL }),
    far: null,
    farSystem: null,
  },
  {
    id: "2",
    title: "Class set by hand: LS",
    story: "A member set the class to LS. Four types are left; they all agree on size, so L is inferred.",
    kind: "unclaimed",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      leadsTo: { value: "LS", source: "hand" },
      handClass: "LS",
      size: { value: "L", source: "inferred" },
      possible: [
        c("U210", "LS", "L", true),
        c("J377", "LS", "L"),
        c("J492", "LS", "L"),
        c("K162", "LS", "L"),
      ],
    }),
    far: null,
    farSystem: null,
  },
  {
    id: "3",
    title: "Size set by hand: S",
    story: "Only frigates fit. Nine types are left with nine different classes, so no class is inferred.",
    kind: "unclaimed",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      size: { value: "S", source: "hand" },
      handSize: "S",
      possible: [
        c("K162", "?", "S"),
        c("E004", "C1", "S"),
        c("L005", "C2", "S"),
        c("Z006", "C3", "S"),
        c("M001", "C4", "S"),
        c("C008", "C5", "S"),
        c("G008", "C6", "S"),
        c("Q003", "NS", "S"),
        c("A009", "C13", "S"),
      ],
    }),
    far: null,
    farSystem: null,
  },
  {
    id: "4",
    title: "K162 entered, class HS by hand: far end inferred",
    story: "Only X702 leads from HS into a C3, so the unknown system's end is inferred X702, and its size with it.",
    kind: "unclaimed",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      type: { value: "K162", source: "entered" },
      leadsTo: { value: "HS", source: "hand" },
      handClass: "HS",
      size: { value: "L", source: "inferred" },
    }),
    far: end({
      system: "unknown",
      type: { value: "X702", source: "inferred" },
      leadsTo: { value: "C3", source: "hole" },
      size: { value: "L", source: "hole" },
    }),
    farSystem: null,
  },
  {
    id: "5",
    title: "Connection to Thera, far end K162: this end inferred F135",
    story: "The Thera side was scanned as a K162. The only type a C3 can hold that leads to Thera is F135.",
    kind: "connection",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      type: { value: "F135", source: "inferred" },
      leadsTo: { value: "Thera", source: "system" },
      size: { value: "M", source: "inferred" },
    }),
    far: end({
      system: "Thera",
      sig: "QRS-404",
      type: { value: "K162", source: "entered" },
      leadsTo: { value: "C3", source: "system" },
      size: { value: "M", source: "inferred" },
    }),
    farSystem: { name: "Thera", class: "Thera" },
  },
  {
    id: "6",
    title: "Connection to HS, nothing entered: size inferred",
    story: "C3 ↔ Hek. Either D845 here and K162 there, or K162 here and X702 there. Both pairs are L.",
    kind: "connection",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      leadsTo: { value: "HS", source: "system" },
      size: { value: "L", source: "inferred" },
      possible: [c("D845", "HS", "L"), c("K162", "HS", "L")],
    }),
    far: end({
      system: "Hek",
      sig: "DEF-456",
      leadsTo: { value: "C3", source: "system" },
      size: { value: "L", source: "inferred" },
      possible: [c("K162", "C3", "L"), c("X702", "C3", "L")],
    }),
    farSystem: { name: "Hek", class: "HS" },
  },
  {
    id: "7",
    title: "Jumped into a C2: K162 ranks first, hand-set C5 overridden",
    story: "Before the jump a member set the class to C5. J160941 turns out to be C2, whose O477 static leads to C3, so a K162 here ranks first.",
    kind: "connection",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      leadsTo: { value: "C2", source: "system" },
      handClass: "C5",
      size: { value: "L", source: "inferred" },
      possible: [
        c("K162", "C2", "L", true, "the far end could be J160941's O477 static"),
        c("I182", "C2", "L"),
      ],
      warnings: [
        {
          kind: "overridden",
          field: "class",
          text: "Class was set to C5 by hand, but J160941 is a C2.",
        },
      ],
    }),
    far: end({
      system: "J160941",
      sig: "GHI-789",
      leadsTo: { value: "C3", source: "system" },
      size: { value: "L", source: "inferred" },
      possible: [c("O477", "C3", "L", true), c("K162", "C3", "L")],
    }),
    farSystem: { name: "J160941", class: "C2" },
  },
  {
    id: "8",
    title: "Contradiction: D845 entered, LS and S set by hand",
    story: "The entered type leads to HS and is L, so its class and size count; the hand-set ones disagree.",
    kind: "unclaimed",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      type: { value: "D845", source: "entered" },
      leadsTo: { value: "HS", source: "hole" },
      handClass: "LS",
      size: { value: "L", source: "hole" },
      handSize: "S",
      warnings: [
        { kind: "overridden", field: "class", text: "Class was set to LS by hand, but D845 leads to HS." },
        { kind: "overridden", field: "size", text: "Size was set to S by hand, but D845 is L." },
      ],
    }),
    far: end({
      system: "unknown",
      type: { value: "K162", source: "inferred" },
      leadsTo: { value: "C3", source: "hole" },
    }),
    farSystem: null,
  },
  {
    id: "9",
    title: "Contradiction: K162 at both ends",
    story: "Both ends were entered as K162. No pair fits, so nothing is possible and nothing is inferred.",
    kind: "connection",
    home: HOME,
    here: end({
      system: HOME.name,
      sig: "ABC-123",
      type: { value: "K162", source: "entered" },
      leadsTo: { value: "HS", source: "system" },
      warnings: [
        { kind: "none-left", field: "type", text: "No hole type fits: both ends are K162, and one end must be the hole that spawned." },
      ],
    }),
    far: end({
      system: "Hek",
      sig: "DEF-456",
      type: { value: "K162", source: "entered" },
      leadsTo: { value: "C3", source: "system" },
      warnings: [
        { kind: "none-left", field: "type", text: "No hole type fits: both ends are K162, and one end must be the hole that spawned." },
      ],
    }),
    farSystem: { name: "Hek", class: "HS" },
  },
];

export const CLASSES = ["HS", "LS", "NS", "C1", "C2", "C3", "C4", "C5", "C6", "C13", "Thera", "Pochven"];
export const SIZES = ["S", "M", "L", "XL"];
