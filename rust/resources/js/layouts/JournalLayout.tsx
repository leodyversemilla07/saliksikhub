import { Head, Link, router } from '@inertiajs/react';
import { BookOpen, Search } from 'lucide-react';
import type { FormEvent, ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

export interface Journal {
    id: number;
    name: string;
    slug: string;
    description: string | null;
    issn: string | null;
    eissn: string | null;
    institution: string;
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
    const name = journal?.name ?? 'SaliksikHub';

    function search(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const data = new FormData(event.currentTarget);
        router.get('/search', { q: String(data.get('q') ?? '').trim() });
    }

    return (
        <>
            <Head title={title === name ? name : `${title} · ${name}`} />
            <div className="flex min-h-screen flex-col bg-background text-foreground">
                <header className="border-b">
                    <div className="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-5 px-6 py-5">
                        <Link href="/" className="inline-flex items-center gap-2 font-semibold">
                            <BookOpen aria-hidden className="size-5" />
                            {name}
                        </Link>
                        {journal && (
                            <nav aria-label="Journal" className="flex flex-wrap gap-5 text-sm">
                                <Link href="/current" className="hover:underline">
                                    Current issue
                                </Link>
                                <Link href="/archives" className="hover:underline">
                                    Archives
                                </Link>
                                <Link href="/announcements" className="hover:underline">
                                    Announcements
                                </Link>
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
                <main className="mx-auto w-full max-w-6xl flex-1 px-6 py-12">{children}</main>
                <footer className="border-t">
                    <div className="mx-auto max-w-6xl px-6 py-6 text-sm text-muted-foreground">
                        {journal?.institution ?? 'SaliksikHub'}
                        {journal?.issn && <span className="ml-4">ISSN {journal.issn}</span>}
                        {journal?.eissn && <span className="ml-4">eISSN {journal.eissn}</span>}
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
