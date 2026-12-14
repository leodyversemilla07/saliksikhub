export const reviewModes = {
    double_anonymous: 'Double-anonymous',
    single_anonymous: 'Single-anonymous',
    open: 'Open review',
} as const;

export type ReviewMode = keyof typeof reviewModes;
