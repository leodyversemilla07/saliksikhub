import { Link } from '@inertiajs/react';
import { Authors } from '@/components/publications';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { DecisionList, type Decision } from './Decisions';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Submission({
    journal,
    submission,
    decision,
    canRevise,
}: {
    journal: Journal;
    decision: Decision | null;
    canRevise: boolean;
    submission: {
        id: number;
        title: string;
        status: string;
        authors: string;
        summary: string;
        keywords: string;
        has_manuscript: boolean;
    };
}) {
    return (
        <JournalLayout journal={journal} title={submission.title}>
            <article className="max-w-3xl">
                <Link href="/author/manuscripts/index" className="text-sm underline">
                    My submissions
                </Link>
                <h1 className="mb-4 mt-5 font-serif text-5xl">{submission.title}</h1>
                <Badge variant="secondary" className="capitalize">
                    {submission.status.replaceAll('_', ' ')}
                </Badge>
                <p className="mt-4">
                    <Authors authors={submission.authors} />
                </p>
                <h2 className="mb-3 mt-8 font-serif text-3xl">Abstract</h2>
                <p className="whitespace-pre-wrap">{submission.summary}</p>
                <p className="mt-5">
                    <strong>Keywords </strong>
                    {submission.keywords}
                </p>
                {submission.has_manuscript && (
                    <a
                        className={buttonVariants({ variant: 'outline', className: 'mt-6' })}
                        href={`/author/manuscripts/${submission.id}/download`}
                    >
                        Download manuscript
                    </a>
                )}
                {['awaiting_author_approval', 'ready_for_publication', 'published'].includes(submission.status) && (
                    <Link
                        href={`/author/manuscripts/${submission.id}/approve`}
                        className={buttonVariants({ variant: 'outline', className: 'ml-3' })}
                    >
                        Publication proof
                    </Link>
                )}
                {decision && (
                    <div className="mt-8">
                        <DecisionList decisions={[decision]} />
                    </div>
                )}
                {canRevise && (
                    <Link
                        className={buttonVariants({ className: 'mt-6' })}
                        href={`/author/manuscripts/${submission.id}/revision`}
                    >
                        Submit a revision
                    </Link>
                )}
            </article>
        </JournalLayout>
    );
}
