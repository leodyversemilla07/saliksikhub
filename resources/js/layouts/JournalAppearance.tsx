import { Head, Link } from '@inertiajs/react';
import type { CSSProperties } from 'react';

type MenuLink = {
    id: number;
    label: string;
    url: string | null;
    open_in_new_tab: boolean;
    children: MenuLink[];
};

export type Theme = {
    colors: Record<string, string>;
    typography: { font_family: string; heading_font: string; base_size: string };
    layout: { header_style: string; footer_style: string; max_width: string };
    branding: { show_journal_name: boolean; show_institution_logo: boolean; favicon_url: string | null };
};

export type JournalAppearance = {
    journalId: number;
    navigation: { header: MenuLink[]; footer: MenuLink[] };
    theme: Theme;
    media: { institutionLogo: string | null; journalLogo: string | null; cover: string | null };
};

const systemFonts = new Set(['Arial', 'Georgia', 'Times New Roman', 'Helvetica', 'system-ui']);

export function ThemeAssets({ theme }: { theme?: Theme }) {
    if (!theme) return null;
    const fonts = [...new Set([theme.typography.font_family, theme.typography.heading_font])]
        .filter((family) => !systemFonts.has(family))
        .map((family) => `${family.toLowerCase().replaceAll(' ', '-')}:400,500,600,700`);
    return (
        <Head>
            {fonts.length > 0 && (
                <link
                    head-key="journal-fonts"
                    rel="stylesheet"
                    href={`https://fonts.bunny.net/css?family=${fonts.join('|')}&display=swap`}
                />
            )}
            {theme.branding.favicon_url && (
                <link head-key="journal-favicon" rel="icon" href={theme.branding.favicon_url} />
            )}
        </Head>
    );
}

export function themeStyle(theme?: Theme): CSSProperties | undefined {
    if (!theme) return undefined;
    const style = Object.fromEntries(
        Object.entries(theme.colors).map(([name, value]) => [`--${name.replaceAll('_', '-')}`, value]),
    );
    return {
        ...style,
        '--card': theme.colors.background,
        '--card-foreground': theme.colors.foreground,
        '--popover': theme.colors.background,
        '--popover-foreground': theme.colors.foreground,
        '--input': theme.colors.border,
        '--ring': theme.colors.primary,
        '--font-sans': `'${theme.typography.font_family}', system-ui, sans-serif`,
        '--font-serif': `'${theme.typography.heading_font}', Georgia, serif`,
        '--journal-width': theme.layout.max_width,
        fontFamily: 'var(--font-sans)',
        fontSize: theme.typography.base_size,
    } as CSSProperties;
}

export function Menu({ items }: { items: MenuLink[] }) {
    return items.map((item) =>
        item.children.length > 0 ? (
            <details key={item.id} className="relative">
                <summary className="cursor-pointer font-medium hover:underline">{item.label}</summary>
                <div className="absolute z-10 mt-2 grid min-w-44 gap-3 rounded-md border bg-popover p-4 text-popover-foreground shadow-sm">
                    {item.url && <Destination item={{ ...item, label: `Overview: ${item.label}` }} />}
                    {item.children.map((child) => (
                        <Destination item={child} key={child.id} />
                    ))}
                </div>
            </details>
        ) : (
            <Destination item={item} key={item.id} />
        ),
    );
}

function Destination({ item }: { item: MenuLink }) {
    const url = item.url;
    if (!url) return null;
    if (!item.open_in_new_tab && url.startsWith('/') && !url.startsWith('//')) {
        return (
            <Link href={url} className="hover:underline">
                {item.label}
            </Link>
        );
    }
    return (
        <a
            className="hover:underline"
            href={url}
            target={item.open_in_new_tab ? '_blank' : undefined}
            rel={item.open_in_new_tab ? 'noopener noreferrer' : undefined}
        >
            {item.label}
        </a>
    );
}
