import { Link } from '@inertiajs/react';
import { Authors } from '@/components/publications';
import { buttonVariants } from '@/components/ui/button';
import EditorialWorkspace from '@/layouts/EditorialWorkspace';
import type { Journal } from '@/layouts/JournalLayout';

const reviewAction = { label: 'Open peer review', suffix: '/reviews' };
const copyeditingAction = { label: 'Open copyediting', suffix: '/copyediting' };
const submissionActions = new Map([
    ['under_review', reviewAction],
    ['awaiting_reviewer_selection', reviewAction],
    ['awaiting_reviewer_assignment', reviewAction],
    ['in_review', reviewAction],
    ['revision_submitted', { label: 'Review author revision', suffix: '/reviews' }],
    ['accepted', copyeditingAction],
    ['in_copyediting', copyeditingAction],
    ['in_production', { label: 'Open production', suffix: '/prepare-publication' }],
    ['proof_changes_requested', { label: 'Open production', suffix: '/prepare-publication' }],
    ['ready_for_publication', { label: 'Prepare publication', suffix: '/prepare-publication' }],
]);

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
    const action = canScreen
        ? { label: 'Initial screening', suffix: '/initial-screening' }
        : submissionActions.get(manuscript.status);

    return (
        <EditorialWorkspace journal={journal} manuscript={manuscript} section="submission" title="Submission details">
            <article className="max-w-3xl">
                <p className="text-sm font-medium">
                    <Authors authors={manuscript.authors} />
                </p>
                <h3 className="mb-2 mt-6 font-medium">Abstract</h3>
                <p className="whitespace-pre-wrap">{manuscript.summary}</p>
                <p className="mt-5">
                    <strong>Keywords </strong>
                    {manuscript.keywords}
                </p>
                <div className="mt-6 flex flex-wrap gap-4">
                    {action && (
                        <Link className={buttonVariants()} href={`${url}${action.suffix}`}>
                            {action.label}
                        </Link>
                    )}
                    {['published', 'published_online_first'].includes(manuscript.status) && (
                        <Link
                            className={buttonVariants({ variant: 'outline' })}
                            href={`/statistics/manuscripts/${manuscript.id}`}
                        >
                            Article usage
                        </Link>
                    )}
                    {manuscript.has_manuscript && (
                        <a className={buttonVariants({ variant: 'outline' })} href={`${url}/download`}>
                            Download manuscript
                        </a>
                    )}
                </div>
            </article>
        </EditorialWorkspace>
    );
}
