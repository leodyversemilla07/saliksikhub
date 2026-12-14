import { Form } from '@inertiajs/react';
import type { ReactNode } from 'react';
import AccountField from '@/components/AccountField';
import ReviewAssignmentControls, { type ReviewActivity } from '@/components/ReviewAssignmentControls';
import ReviewFormAnswers, { type ReviewForm } from '@/components/ReviewFormAnswers';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import EditorialWorkspace, { type EditorialSubmission } from '@/layouts/EditorialWorkspace';
import type { Journal } from '@/layouts/JournalLayout';
import { reviewModes, type ReviewMode } from '@/lib/review-modes';

type AssignedReview = {
    id: number;
    reviewer_id: number;
    name: string;
    status: string;
    review_round: number;
    recommendation: string | null;
    author_comments: string | null;
    confidential_comments: string | null;
    response_due_date: string | null;
    due_date: string | null;
    extension_reason: string | null;
    requested_due_date: string | null;
    form_answers: Record<string, string | null> | null;
};

type ReviewRound = {
    number: number;
    closed: boolean;
    has_file: boolean;
    anonymized: boolean;
    review_mode: ReviewMode | 'legacy';
    review_form: ReviewForm | null;
};

type Supplement = {
    round_number: number;
    position: number;
    name: string;
};

export default function ReviewAssignments({
    journal,
    manuscript,
    reviewers,
    reviews,
    rounds,
    supplements,
    activeRound,
    nextRound,
    reviewMode,
    reviewForms,
    activity,
    canOpen,
    canAssign,
}: {
    journal: Journal;
    manuscript: EditorialSubmission;
    reviewers: { id: number; name: string }[];
    reviews: AssignedReview[];
    rounds: ReviewRound[];
    supplements: Supplement[];
    activeRound: number | null;
    nextRound: number;
    reviewMode: ReviewMode;
    reviewForms: { id: number; title: string }[];
    activity: ReviewActivity[];
    canOpen: boolean;
    canAssign: boolean;
}) {
    const url = `/editor/manuscripts/${manuscript.id}`;

    return (
        <EditorialWorkspace journal={journal} manuscript={manuscript} section="review" title="Peer reviews">
            {canOpen && (
                <Card className="mb-6 max-w-3xl">
                    <CardHeader>
                        <CardTitle>Open round {nextRound}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <Form action={`${url}/review-rounds`} method="post" className="grid gap-4">
                            {({ processing, errors }) => (
                                <>
                                    <input type="hidden" name="review_round" value={nextRound} />
                                    <input type="hidden" name="review_mode" value={reviewMode} />
                                    <p className="text-sm font-medium">{reviewModes[reviewMode]}</p>
                                    {reviewForms.length > 0 && (
                                        <label className="grid gap-2 text-sm">
                                            Review form
                                            <select
                                                name="review_form_id"
                                                className="rounded-md border bg-background px-3 py-2"
                                            >
                                                <option value="">Standard review report</option>
                                                {reviewForms.map((form) => (
                                                    <option key={form.id} value={form.id}>
                                                        {form.title}
                                                    </option>
                                                ))}
                                            </select>
                                        </label>
                                    )}
                                    {errors.review_form_id && (
                                        <p role="alert" className="text-sm text-destructive">
                                            {errors.review_form_id}
                                        </p>
                                    )}
                                    <p className="text-sm text-muted-foreground">
                                        {reviewMode === 'double_anonymous'
                                            ? 'Upload an anonymized manuscript and remove identifying details and metadata from all shared files.'
                                            : 'The round uses the current manuscript unless you upload a separate review copy.'}
                                    </p>
                                    <AccountField
                                        type="file"
                                        name="anonymized_manuscript"
                                        label={
                                            reviewMode === 'double_anonymous'
                                                ? 'Anonymized manuscript (PDF or DOCX)'
                                                : 'Review copy (optional, PDF or DOCX)'
                                        }
                                        accept=".pdf,.docx"
                                        required={reviewMode === 'double_anonymous'}
                                        error={errors.anonymized_manuscript}
                                    />
                                    <AccountField
                                        type="file"
                                        name="supplements[]"
                                        label="Supplementary files (optional, up to 4)"
                                        accept=".pdf,.docx,.png,.jpg,.jpeg"
                                        multiple
                                        error={errors.supplements}
                                    />
                                    <p className="text-xs text-muted-foreground">
                                        Supplementary files can be PDF, DOCX, PNG, or JPEG. Each upload can be up to 10
                                        MB.
                                    </p>
                                    <Button type="submit" className="w-fit" disabled={processing}>
                                        Open round {nextRound}
                                    </Button>
                                    {(errors.review_round || errors.review_mode) && (
                                        <p role="alert" className="mt-2 text-sm text-destructive">
                                            {errors.review_round ?? errors.review_mode}
                                        </p>
                                    )}
                                </>
                            )}
                        </Form>
                    </CardContent>
                </Card>
            )}
            {rounds.length === 0 && !canOpen && (
                <p className="text-sm text-muted-foreground">No review round has been opened for this submission.</p>
            )}
            <div className="grid max-w-3xl gap-6">
                {rounds.map((round) => {
                    const assignments = reviews.filter((review) => review.review_round === round.number);
                    return (
                        <section
                            key={round.number}
                            aria-labelledby={`round-${round.number}`}
                            className="grid gap-4 rounded-lg border p-4 sm:p-5"
                        >
                            <div className="flex flex-wrap items-center justify-between gap-3">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h3 id={`round-${round.number}`} className="font-semibold">
                                        Round {round.number}
                                    </h3>
                                    <Badge variant={round.closed ? 'outline' : 'secondary'}>
                                        {round.closed ? 'Closed' : 'Open'}
                                    </Badge>
                                    {round.review_mode !== 'legacy' && (
                                        <span className="text-sm text-muted-foreground">
                                            {reviewModes[round.review_mode]}
                                        </span>
                                    )}
                                </div>
                                {round.has_file && (
                                    <a
                                        href={`${url}/review-rounds/${round.number}/download`}
                                        className={buttonVariants({ variant: 'outline', size: 'sm' })}
                                    >
                                        {round.anonymized
                                            ? round.review_mode === 'double_anonymous'
                                                ? 'Download anonymized manuscript'
                                                : 'Download review copy'
                                            : 'Download round manuscript'}
                                    </a>
                                )}
                            </div>
                            {!round.has_file && (
                                <p className="text-sm text-muted-foreground">
                                    The original file for this legacy round is unavailable.
                                </p>
                            )}
                            {round.review_form && (
                                <p className="text-sm text-muted-foreground">Review form · {round.review_form.title}</p>
                            )}
                            <RoundSupplements
                                url={`${url}/review-rounds/${round.number}`}
                                files={supplements.filter((file) => file.round_number === round.number)}
                            />
                            {canAssign &&
                                activeRound === round.number &&
                                (reviewers.length > 0 ? (
                                    <AssignReviewers url={url} number={round.number} reviewers={reviewers} />
                                ) : (
                                    <p className="text-sm text-muted-foreground">
                                        No eligible reviewers are registered in this journal.
                                    </p>
                                ))}
                            {assignments.length === 0 && (
                                <p className="text-sm text-muted-foreground">No reviewers assigned to this round.</p>
                            )}
                            {assignments.map((review) => (
                                <ReviewerReport
                                    key={review.id}
                                    review={review}
                                    form={round.review_form}
                                    controls={
                                        <ReviewAssignmentControls
                                            path={`${url}/reviews/${review.id}`}
                                            canManage={
                                                canAssign &&
                                                activeRound === round.number &&
                                                ['invited', 'accepted', 'in_progress'].includes(review.status)
                                            }
                                            status={review.status}
                                            dueDate={review.due_date}
                                            responseDue={review.response_due_date}
                                            requestedDue={review.requested_due_date}
                                            replacements={reviewers.filter(
                                                (candidate) =>
                                                    !assignments.some(
                                                        (assigned) => assigned.reviewer_id === candidate.id,
                                                    ),
                                            )}
                                            activity={activity.filter((event) => event.review_id === review.id)}
                                        />
                                    }
                                />
                            ))}
                        </section>
                    );
                })}
            </div>
        </EditorialWorkspace>
    );
}

function RoundSupplements({ url, files }: { url: string; files: Supplement[] }) {
    if (files.length === 0) return null;

    return (
        <div className="grid gap-2 text-sm">
            <h4 className="font-medium">Supplementary files</h4>
            <ul className="flex flex-wrap gap-x-4 gap-y-2">
                {files.map((file) => (
                    <li key={file.position}>
                        <a href={`${url}/files/${file.position}`} className="underline underline-offset-4">
                            {file.name}
                        </a>
                    </li>
                ))}
            </ul>
        </div>
    );
}

function AssignReviewers({
    url,
    number,
    reviewers,
}: {
    url: string;
    number: number;
    reviewers: { id: number; name: string }[];
}) {
    return (
        <Form action={`${url}/assign-reviewers`} method="post" className="grid max-w-xl gap-4">
            {({ processing, errors }) => (
                <>
                    <input type="hidden" name="review_round" value={number} />
                    <fieldset className="grid gap-3 rounded-md border p-4">
                        <legend className="px-2 font-medium">Assign reviewers</legend>
                        {reviewers.map((reviewer) => (
                            <label className="flex items-center gap-2 text-sm" key={reviewer.id}>
                                <input type="checkbox" name="reviewer_ids[]" value={reviewer.id} />
                                {reviewer.name}
                            </label>
                        ))}
                        {errors.reviewer_ids && (
                            <span role="alert" className="text-destructive">
                                {errors.reviewer_ids}
                            </span>
                        )}
                    </fieldset>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <AccountField
                            label="Response due (optional, UTC)"
                            name="response_due_date"
                            type="date"
                            error={errors.response_due_date}
                        />
                        <AccountField
                            label="Report due (UTC)"
                            name="due_date"
                            type="date"
                            required
                            error={errors.due_date}
                        />
                    </div>
                    {errors.review_round && (
                        <p role="alert" className="text-sm text-destructive">
                            {errors.review_round}
                        </p>
                    )}
                    <Button type="submit" disabled={processing} className="w-fit">
                        Send invitations
                    </Button>
                </>
            )}
        </Form>
    );
}

function ReviewerReport({
    review,
    form,
    controls,
}: {
    review: AssignedReview;
    form: ReviewForm | null;
    controls: ReactNode;
}) {
    return (
        <Card>
            <CardHeader>
                <CardTitle>{review.name}</CardTitle>
                <div className="flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
                    <Badge variant="secondary" className="capitalize">
                        {review.status.replaceAll('_', ' ')}
                    </Badge>
                    {review.response_due_date && (
                        <time dateTime={review.response_due_date}>
                            Response due {review.response_due_date.slice(0, 10)}
                        </time>
                    )}
                    {review.due_date && (
                        <time dateTime={review.due_date}>Report due {review.due_date.slice(0, 10)}</time>
                    )}
                </div>
            </CardHeader>
            <CardContent className="space-y-4 text-sm">
                {controls}
                {review.extension_reason && (
                    <p>
                        <strong>Extension request </strong>
                        {review.requested_due_date && (
                            <time dateTime={review.requested_due_date}>
                                {review.requested_due_date.slice(0, 10)} ·{' '}
                            </time>
                        )}
                        {review.extension_reason}
                    </p>
                )}
                {review.status === 'completed' && (
                    <>
                        {form && <ReviewFormAnswers form={form} answers={review.form_answers} />}
                        <p className="capitalize">
                            <strong>Recommendation </strong>
                            {review.recommendation?.replaceAll('_', ' ')}
                        </p>
                        <p className="whitespace-pre-wrap">
                            <strong>Comments for the author </strong>
                            {review.author_comments}
                        </p>
                        {review.confidential_comments && (
                            <p className="whitespace-pre-wrap">
                                <strong>Confidential comments </strong>
                                {review.confidential_comments}
                            </p>
                        )}
                    </>
                )}
            </CardContent>
        </Card>
    );
}
