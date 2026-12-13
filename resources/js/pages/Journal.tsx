import { Link, router, usePage } from '@inertiajs/react';
import RichText from '@/components/RichText';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import type { JournalAppearance } from '@/layouts/JournalAppearance';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type JournalPage = { id: number; title: string; slug: string; meta_description: string | null };
type Section = { id: number; type: string; content: Record<string, unknown> | null };

function sectionText(section: Section, field: string) {
    const value = section.content?.[field];
    return typeof value === 'string' ? value : null;
}

export default function JournalPageView({
    journal,
    journals,
    page,
    pages,
    sections,
    subscriptionPlans,
}: {
    journal: Journal | null;
    journals: Journal[];
    page: JournalPage | null;
    pages: JournalPage[];
    sections: Section[];
    subscriptionPlans: boolean;
}) {
    const inertia = usePage<{ journalAppearance?: JournalAppearance | null }>();
    const cover =
        inertia.url.split('?')[0] === '/' && inertia.props.journalAppearance?.journalId === journal?.id
            ? inertia.props.journalAppearance?.media.cover
            : null;
    const title = page?.title ?? journal?.name ?? 'SaliksikHub';

    return (
        <JournalLayout journal={journal} title={title}>
            {cover && <img src={cover} alt="" className="mb-8 max-h-72 w-full rounded-xl object-cover" />}
            <div className="max-w-3xl">
                {journal && <p className="mb-3 text-sm text-muted-foreground">{journal.institution}</p>}
                <h1 className="font-serif text-5xl tracking-tight md:text-6xl">{title}</h1>
                {(page?.meta_description || journal?.description) && (
                    <p className="mt-5 text-lg text-muted-foreground">
                        {page?.meta_description || journal?.description}
                    </p>
                )}
                {!journal && (
                    <Link className="mt-5 inline-block underline" href="/install">
                        Install SaliksikHub
                    </Link>
                )}
            </div>
            {journals.length > 1 && journal && (
                <label className="mt-8 inline-grid gap-2 text-sm">
                    Journal
                    <select
                        className="rounded-md border bg-background px-3 py-2"
                        value={journal.id}
                        onChange={(event) => router.post(`/journals/${event.currentTarget.value}/switch`)}
                    >
                        {journals.map((entry) => (
                            <option key={entry.id} value={entry.id}>
                                {entry.name}
                            </option>
                        ))}
                    </select>
                </label>
            )}
            {(pages.length > 0 || subscriptionPlans) && (
                <nav aria-label="Journal pages" className="mt-8 flex flex-wrap gap-4 text-sm">
                    {pages.map((entry) => (
                        <Link className="underline" key={entry.id} href={`/page/${encodeURIComponent(entry.slug)}`}>
                            {entry.title}
                        </Link>
                    ))}
                    {subscriptionPlans && journal && (
                        <Link className="underline" href={`/journals/${journal.id}/subscriptions`}>
                            Subscriptions
                        </Link>
                    )}
                </nav>
            )}
            <div className="mt-10 grid gap-5">
                {sections.map((section) => {
                    const heading = sectionText(section, 'title');
                    const body =
                        sectionText(section, 'html') ??
                        sectionText(section, 'body') ??
                        sectionText(section, 'text') ??
                        sectionText(section, 'subtitle') ??
                        sectionText(section, 'description');
                    if (!heading && !body) return null;

                    return (
                        <Card key={section.id}>
                            {heading && (
                                <CardHeader>
                                    <CardTitle>{heading}</CardTitle>
                                </CardHeader>
                            )}
                            {body && (
                                <CardContent className="whitespace-pre-wrap text-muted-foreground">
                                    <RichText content={body} />
                                </CardContent>
                            )}
                        </Card>
                    );
                })}
            </div>
        </JournalLayout>
    );
}
