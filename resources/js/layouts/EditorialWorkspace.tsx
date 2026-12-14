import { Head, Link } from '@inertiajs/react';
import {
    ArrowLeft,
    BookOpen,
    Files,
    FileText,
    ListChecks,
    PencilLine,
    MessageCircle,
    MessagesSquare,
} from 'lucide-react';
import type { ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import type { Journal } from '@/layouts/JournalLayout';
import { cn } from '@/lib/utils';

export type EditorialSubmission = { id: number; title: string; status: string };

type Section = 'submission' | 'review' | 'decisions' | 'copyediting' | 'production' | 'publication' | 'discussions';

const productionStatuses = [
    'in_production',
    'proof_changes_requested',
    'awaiting_author_approval',
    'ready_for_publication',
    'published',
];
const copyeditingStatuses = ['accepted', 'in_copyediting', ...productionStatuses];
const publicationStatuses = ['ready_for_publication', 'published', 'published_online_first'];

export default function EditorialWorkspace({
    journal,
    manuscript,
    section,
    title,
    children,
}: {
    journal: Journal;
    manuscript: EditorialSubmission;
    section: Section;
    title: string;
    children: ReactNode;
}) {
    const base = `/editor/manuscripts/${manuscript.id}`;
    const sections = [
        { key: 'submission', name: 'Submission', icon: FileText, href: base },
        { key: 'review', name: 'Peer review', icon: MessagesSquare, href: `${base}/reviews` },
        { key: 'decisions', name: 'Decisions', icon: ListChecks, href: `${base}/decisions` },
        {
            key: 'copyediting',
            name: 'Copyediting',
            icon: PencilLine,
            href: copyeditingStatuses.includes(manuscript.status) ? `${base}/copyediting` : null,
        },
        {
            key: 'production',
            name: 'Production',
            icon: Files,
            href:
                productionStatuses.includes(manuscript.status) || section === 'production'
                    ? `${base}/prepare-publication`
                    : null,
        },
        {
            key: 'publication',
            name: 'Publication',
            icon: BookOpen,
            href: publicationStatuses.includes(manuscript.status) ? `${base}/versions` : null,
        },
        { key: 'discussions', name: 'Discussions', icon: MessageCircle, href: `${base}/discussions` },
    ];

    return (
        <div className="min-h-screen bg-muted/30 text-foreground">
            <Head title={`${title} · ${manuscript.title} · ${journal.name}`} />
            <header className="border-b bg-background">
                <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-4 sm:px-8">
                    <Link
                        className="inline-flex items-center gap-2 text-sm font-medium hover:underline"
                        href="/editor/manuscripts"
                    >
                        <ArrowLeft aria-hidden className="size-4" />
                        Editorial queue
                    </Link>
                    <span className="text-sm text-muted-foreground">{journal.name}</span>
                </div>
            </header>

            <main className="mx-auto max-w-7xl px-4 py-7 sm:px-8 sm:py-10">
                <div className="mb-7 grid gap-3 sm:mb-9">
                    <div className="flex flex-wrap items-center gap-3 text-sm">
                        <span className="text-muted-foreground">Submission #{manuscript.id}</span>
                        <Badge variant="outline" className="bg-background capitalize">
                            {manuscript.status.replaceAll('_', ' ')}
                        </Badge>
                    </div>
                    <h1 className="max-w-4xl wrap-break-word font-serif text-4xl leading-tight sm:text-5xl">
                        {manuscript.title}
                    </h1>
                </div>

                <div className="grid min-w-0 gap-4 lg:grid-cols-[13rem_minmax(0,1fr)] lg:items-start lg:gap-7">
                    <nav
                        aria-label="Manuscript workflow"
                        className="min-w-0 rounded-xl border bg-background p-2 lg:sticky lg:top-5"
                    >
                        <ul className="grid grid-cols-2 gap-1 sm:flex sm:flex-wrap lg:grid lg:grid-cols-1">
                            {sections.map(({ key, name, icon: Icon, href }) => {
                                const current = key === section;
                                const className = cn(
                                    'flex min-h-10 items-center gap-2.5 rounded-md px-3 py-2 text-sm',
                                    current
                                        ? 'bg-primary font-medium text-primary-foreground'
                                        : 'text-muted-foreground',
                                );
                                const label = (
                                    <>
                                        <Icon aria-hidden className="size-4 shrink-0" />
                                        {name}
                                    </>
                                );

                                return (
                                    <li key={key}>
                                        {href ? (
                                            <Link
                                                href={href}
                                                aria-current={current ? 'step' : undefined}
                                                className={cn(
                                                    className,
                                                    !current && 'hover:bg-muted hover:text-foreground',
                                                )}
                                            >
                                                {label}
                                            </Link>
                                        ) : (
                                            <span aria-disabled="true" className={cn(className, 'opacity-60')}>
                                                {label}
                                            </span>
                                        )}
                                    </li>
                                );
                            })}
                        </ul>
                    </nav>

                    <section
                        aria-labelledby="editorial-section"
                        className="min-w-0 rounded-xl border bg-background p-4 sm:p-7"
                    >
                        <h2 id="editorial-section" className="mb-6 text-xl font-semibold tracking-tight">
                            {title}
                        </h2>
                        {children}
                    </section>
                </div>
            </main>
        </div>
    );
}
