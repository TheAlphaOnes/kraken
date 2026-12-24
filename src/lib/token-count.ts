const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

/** Such as "84K" or "2.1B". */
export const tokenCount = (tokens: number): string => compact.format(tokens);
