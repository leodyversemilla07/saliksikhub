import { Head, Link, router, usePage } from '@inertiajs/react';
import { BookOpen, Search } from 'lucide-react';
import type { FormEvent, ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Menu, ThemeAssets, themeStyle, type JournalAppearance } from './JournalAppearance';

export interface Journal {
    id: number;
    name: string;
    slug: string;
    description: string | null;
    issn: string | null;
    eissn: string | null;
    institution: string;
    is_active: boolean;
}

export default function JournalLayout({
    journal,
    title,
    children,
}: {
    journal: Journal | null;
    title: string;
    children: ReactNode;
}) {
    const { journalAppearance } = usePage<{ journalAppearance?: JournalAppearance | null }>().props;
    const appearance = journalAppearance?.journalId === journal?.id ? journalAppearance : null;
    const theme = appearance?.theme;
    const name = journal?.name ?? 'SaliksikHub';
    const width = '[max-width:var(--journal-width,72rem)]';
    const centered = theme?.layout.header_style === 'centered';
    const minimal = theme?.layout.header_style === 'minimal';
    const institutionLogo = theme?.branding.show_institution_logo ? appearance?.media.institutionLogo : null;
    const journalLogo = appearance?.media.journalLogo;

    function search(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const query = new FormData(event.currentTarget).get('q');
        if (typeof query === 'string') {
            router.get('/search', { q: query.trim() });
        }
    }

    return (
        <>
            <Head title={title === name ? name : `${title} · ${name}`} />
            <ThemeAssets theme={theme} />
            <div className="flex min-h-screen flex-col bg-background text-foreground" style={themeStyle(theme)}>
                <header className="border-b">
                    <div className={`mx-auto flex flex-wrap items-center justify-between gap-5 px-6 py-5 ${width}`}>
                        <Link
                            aria-label={name}
                            href="/"
                            className={`inline-flex items-center gap-2 font-semibold ${centered ? 'w-full justify-center' : ''}`}
                        >
                            {!minimal && institutionLogo && (
                                <img
                                    src={institutionLogo}
                                    className="h-10 w-auto max-w-24 object-contain"
                                    alt={journal?.institution ?? ''}
                                />
                            )}
                            {!minimal && journalLogo && (
                                <img src={journalLogo} className="h-10 w-auto max-w-24 object-contain" alt="" />
                            )}
                            {(minimal
                                ? theme?.branding.show_journal_name === false
                                : !journalLogo && !institutionLogo) && <BookOpen aria-hidden className="size-5" />}
                            {theme?.branding.show_journal_name !== false && name}
                        </Link>
                        {journal && (
                            <nav aria-label="Journal" className="flex flex-wrap gap-5 text-sm">
                                {appearance?.navigation.header.length ? (
                                    <Menu items={appearance.navigation.header} />
                                ) : (
                                    <>
                                        <Link href="/current" className="hover:underline">
                                            Current issue
                                        </Link>
                                        <Link href="/archives" className="hover:underline">
                                            Archives
                                        </Link>
                                        <Link href="/announcements" className="hover:underline">
                                            Announcements
                                        </Link>
                                    </>
                                )}
                                <Link href="/login" className="hover:underline">
                                    Sign in
                                </Link>
                            </nav>
                        )}
                        {journal && (
                            <form onSubmit={search} className="flex items-center gap-2">
                                <Input
                                    type="search"
                                    name="q"
                                    aria-label="Search articles"
                                    placeholder="Search articles"
                                    maxLength={250}
                                />
                                <Button type="submit" size="icon" variant="outline" aria-label="Search">
                                    <Search aria-hidden />
                                </Button>
                            </form>
                        )}
                    </div>
                </header>
                <main className={`mx-auto w-full flex-1 px-6 py-12 ${width}`}>{children}</main>
                <footer className="border-t">
                    <div
                        className={`mx-auto grid gap-4 px-6 py-6 text-sm text-muted-foreground ${width} ${theme?.layout.footer_style === 'minimal' ? 'sm:flex sm:items-center sm:justify-between' : ''}`}
                    >
                        <div>
                            {journal?.institution ?? 'SaliksikHub'}
                            {journal?.issn && <span className="ml-4">ISSN {journal.issn}</span>}
                            {journal?.eissn && <span className="ml-4">eISSN {journal.eissn}</span>}
                            {theme?.layout.footer_style === 'expanded' && (
                                <Link href="/contact" className="ml-4 underline">
                                    Contact
                                </Link>
                            )}
                        </div>
                        {!!appearance?.navigation.footer.length && (
                            <nav aria-label="Footer" className="flex flex-wrap gap-5">
                                <Menu items={appearance.navigation.footer} />
                            </nav>
                        )}
                    </div>
                </footer>
            </div>
        </>
    );
}

export function PageNavigation({
    page,
    lastPage,
    url,
}: {
    page: number;
    lastPage: number;
    url: (page: number) => string;
}) {
    if (lastPage <= 1 && page === 1) return null;
    return (
        <nav aria-label="Pagination" className="mt-8 flex flex-wrap items-center gap-4 text-sm">
            {page > 1 && (
                <Link href={url(Math.min(page - 1, lastPage))} className="underline">
                    Previous
                </Link>
            )}
            <span>
                Page {page} of {lastPage}
            </span>
            {page < lastPage && (
                <Link href={url(page + 1)} className="underline">
                    Next
                </Link>
            )}
        </nav>
    );
}
