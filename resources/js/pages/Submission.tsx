import { Form, Link } from '@inertiajs/react';
import CheckoutGateway from '@/components/CheckoutGateway';
import { Authors } from '@/components/publications';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { DecisionList, type Decision } from './Decisions';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Submission({
    journal,
    submission,
    decision,
    canRevise,
    fees,
    openReviewers,
}: {
    journal: Journal;
    decision: Decision | null;
    canRevise: boolean;
    fees: { key: string; title: string; amount_minor: number; currency: string; gateways: string[] }[];
    openReviewers: { review_id: number; name: string; review_round: number }[];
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
                <Link
                    href={`/author/manuscripts/${submission.id}/discussions`}
                    className={buttonVariants({ variant: 'outline', className: 'mt-6 ml-3' })}
                >
                    Stage discussions
                </Link>
                {['awaiting_author_approval', 'proof_changes_requested', 'ready_for_publication', 'published'].includes(
                    submission.status,
                ) && (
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
                {openReviewers.length > 0 && (
                    <section className="mt-8 grid gap-3 border-t pt-5">
                        <h2 className="font-serif text-2xl">Open review participants</h2>
                        <ul className="grid gap-2 text-sm">
                            {openReviewers.map((reviewer) => (
                                <li key={reviewer.review_id}>
                                    {reviewer.name}{' '}
                                    <span className="text-muted-foreground">· Round {reviewer.review_round}</span>
                                </li>
                            ))}
                        </ul>
                    </section>
                )}
                {canRevise && (
                    <Link
                        className={buttonVariants({ className: 'mt-6' })}
                        href={`/author/manuscripts/${submission.id}/revision`}
                    >
                        Submit a revision
                    </Link>
                )}
                {fees.length > 0 && (
                    <section className="mt-8 grid gap-3 border-t pt-5" aria-labelledby="fees-heading">
                        <div className="flex items-center justify-between gap-3">
                            <h2 id="fees-heading" className="font-serif text-2xl">
                                Manuscript fees
                            </h2>
                            <Link href="/payments" className="text-sm underline">
                                Payment history
                            </Link>
                        </div>
                        {fees.map((fee) => (
                            <Form
                                key={fee.key}
                                action={`/author/manuscripts/${submission.id}/payments/${fee.key}`}
                                method="post"
                                errorBag={fee.key}
                                className="flex flex-wrap items-center gap-3"
                            >
                                {({ processing, errors }) => (
                                    <>
                                        <input type="hidden" name="amount_minor" value={fee.amount_minor} />
                                        <input type="hidden" name="currency" value={fee.currency} />
                                        <CheckoutGateway gateways={fee.gateways} error={errors.gateway} />
                                        <Button
                                            type="submit"
                                            variant="outline"
                                            disabled={processing || fee.gateways.length === 0}
                                        >
                                            {fee.title} · {fee.currency} {(fee.amount_minor / 100).toFixed(2)}
                                        </Button>
                                        {errors.amount_minor && (
                                            <span role="alert" className="text-sm text-destructive">
                                                {errors.amount_minor}
                                            </span>
                                        )}
                                    </>
                                )}
                            </Form>
                        ))}
                    </section>
                )}
            </article>
        </JournalLayout>
    );
}
