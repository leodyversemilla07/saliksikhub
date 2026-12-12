import { Link } from '@inertiajs/react';
import { Authors } from '@/components/publications';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function EditorialManuscript({
    journal,
    manuscript,
    canScreen,
}: {
    journal: Journal;
    manuscript: {
        id: number;
        title: string;
        status: string;
        authors: string;
        summary: string;
        keywords: string;
        has_manuscript: boolean;
    };
    canScreen: boolean;
}) {
    const url = `/editor/manuscripts/${manuscript.id}`;

    return (
        <JournalLayout journal={journal} title={manuscript.title}>
            <article className="max-w-3xl">
                <Link href="/editor/manuscripts" className="text-sm underline">
                    Editorial manuscripts
                </Link>
                <h1 className="mb-4 mt-5 font-serif text-5xl">{manuscript.title}</h1>
                <Badge variant="secondary" className="capitalize">
                    {manuscript.status.replaceAll('_', ' ')}
                </Badge>
                <p className="mt-4">
                    <Authors authors={manuscript.authors} />
                </p>
                <h2 className="mb-3 mt-8 font-serif text-3xl">Abstract</h2>
                <p className="whitespace-pre-wrap">{manuscript.summary}</p>
                <p className="mt-5">
                    <strong>Keywords </strong>
                    {manuscript.keywords}
                </p>
                <div className="mt-6 flex flex-wrap gap-4">
                    {canScreen && (
                        <Link className={buttonVariants()} href={`${url}/initial-screening`}>
                            Initial screening
                        </Link>
                    )}
                    <Link className={buttonVariants({ variant: 'outline' })} href={`${url}/decisions`}>
                        Editorial decisions
                    </Link>
                    {['published', 'published_online_first'].includes(manuscript.status) && (
                        <>
                            <Link className={buttonVariants({ variant: 'outline' })} href={`${url}/versions`}>
                                Publication versions
                            </Link>
                            <Link
                                className={buttonVariants({ variant: 'outline' })}
                                href={`/statistics/manuscripts/${manuscript.id}`}
                            >
                                Article usage
                            </Link>
                        </>
                    )}
                    {[
                        'accepted',
                        'in_copyediting',
                        'awaiting_author_approval',
                        'ready_for_publication',
                        'published',
                    ].includes(manuscript.status) && (
                        <Link className={buttonVariants()} href={`${url}/prepare-publication`}>
                            Publication preparation
                        </Link>
                    )}
                    {!canScreen && (
                        <Link className={buttonVariants({ variant: 'outline' })} href={`${url}/reviews`}>
                            Peer reviews
                        </Link>
                    )}
                    {manuscript.has_manuscript && (
                        <a className={buttonVariants({ variant: 'outline' })} href={`${url}/download`}>
                            Download manuscript
                        </a>
                    )}
                </div>
            </article>
        </JournalLayout>
    );
}
