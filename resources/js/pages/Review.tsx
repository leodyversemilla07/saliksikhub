import { Form, Link, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';
import AccountField from '@/components/AccountField';
import { Authors } from '@/components/publications';
import ReviewFormAnswers, { type ReviewForm } from '@/components/ReviewFormAnswers';
import { Badge } from '@/components/ui/badge';
import { Button, buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';
import { reviewModes, type ReviewMode } from '@/lib/review-modes';

type Review = {
    id: number;
    title: string;
    authors?: string;
    review_mode: ReviewMode | 'legacy';
    status: string;
    review_round: number;
    response_due_date: string | null;
    due_date: string | null;
    extension_requested: boolean;
    summary: string;
    recommendation: string | null;
    author_comments: string | null;
    confidential_comments: string | null;
    quality_rating: number | null;
    originality_rating: number | null;
    methodology_rating: number | null;
    significance_rating: number | null;
    has_manuscript: boolean;
    review_form: ReviewForm | null;
    form_answers: Record<string, string | null> | null;
};

const ratings = [
    ['quality_rating', 'Quality'],
    ['originality_rating', 'Originality'],
    ['methodology_rating', 'Methodology'],
    ['significance_rating', 'Significance'],
] as const;

export default function Review({
    journal,
    review,
    supplements,
}: {
    journal: Journal;
    review: Review;
    supplements: { position: number; name: string }[];
}) {
    const path = `/reviewer/reviews/${review.id}`;
    const active = review.status === 'accepted' || review.status === 'in_progress';
    const form = useForm({
        recommendation: review.recommendation ?? '',
        author_comments: review.author_comments ?? '',
        confidential_comments: review.confidential_comments ?? '',
        quality_rating: review.quality_rating ?? '',
        originality_rating: review.originality_rating ?? '',
        methodology_rating: review.methodology_rating ?? '',
        significance_rating: review.significance_rating ?? '',
        annotated_file: null as File | null,
        form_answers: Object.fromEntries(
            review.review_form?.questions.map((_, index) => [`q${index}`, review.form_answers?.[`q${index}`] ?? '']) ??
                [],
        ) as Record<string, string>,
    });

    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        form.post(`${path}/submit`);
    }

    return (
        <JournalLayout journal={journal} title={review.title}>
            <div className="max-w-3xl">
                <Link href="/reviewer/reviews" className="text-sm underline">
                    My reviews
                </Link>
                <h1 className="mb-4 mt-4 font-serif text-5xl">{review.title}</h1>
                {review.authors && (
                    <p className="mb-4">
                        <Authors authors={review.authors} />
                    </p>
                )}
                <div className="flex flex-wrap items-center gap-4 text-sm text-muted-foreground">
                    <Badge variant="secondary" className="capitalize">
                        {review.status.replaceAll('_', ' ')}
                    </Badge>
                    <span>Round {review.review_round}</span>
                    {review.review_mode !== 'legacy' && <span>{reviewModes[review.review_mode]}</span>}
                    {review.status === 'invited' && review.response_due_date && (
                        <time dateTime={review.response_due_date}>
                            Respond by {review.response_due_date.slice(0, 10)} (UTC)
                        </time>
                    )}
                    {review.due_date && (
                        <time dateTime={review.due_date}>Report due {review.due_date.slice(0, 10)} (UTC)</time>
                    )}
                </div>
                {(['invited', 'completed'].includes(review.status) || active) && (
                    <Link href={`${path}/conversation`} className="mt-4 inline-block text-sm underline">
                        Review discussion
                    </Link>
                )}
                <h2 className="mb-3 mt-8 font-serif text-3xl">Abstract</h2>
                <p className="whitespace-pre-wrap">{review.summary}</p>
                {review.has_manuscript && (active || review.status === 'completed') && (
                    <a href={`${path}/download`} className={buttonVariants({ variant: 'outline', className: 'mt-6' })}>
                        Download manuscript for round {review.review_round}
                    </a>
                )}
                {supplements.length > 0 && (
                    <section className="mt-6 grid gap-2">
                        <h2 className="font-medium">Supplementary files</h2>
                        <ul className="flex flex-wrap gap-x-4 gap-y-2 text-sm">
                            {supplements.map((file) => (
                                <li key={file.position}>
                                    <a href={`${path}/files/${file.position}`} className="underline underline-offset-4">
                                        {file.name}
                                    </a>
                                </li>
                            ))}
                        </ul>
                    </section>
                )}
                {review.status === 'invited' && (
                    <Form action={`${path}/accept`} method="post" className="mt-6">
                        {({ processing }) => (
                            <Button type="submit" disabled={processing}>
                                Accept invitation
                            </Button>
                        )}
                    </Form>
                )}
                {(review.status === 'invited' || review.status === 'accepted') && (
                    <Form action={`${path}/decline`} method="post" className="mt-6 grid max-w-md gap-3">
                        {({ processing, errors }) => (
                            <>
                                <AccountField
                                    name="reason"
                                    label="Reason for declining (optional)"
                                    maxLength={1000}
                                    error={errors.reason}
                                />
                                <Button type="submit" variant="outline" disabled={processing} className="w-fit">
                                    Decline invitation
                                </Button>
                            </>
                        )}
                    </Form>
                )}
                {active && (
                    <>
                        <form onSubmit={submit} className="mt-10 grid gap-5 border-t pt-8">
                            <h2 className="font-serif text-3xl">Review report</h2>
                            {review.review_form && (
                                <fieldset className="grid gap-4 rounded-lg border p-4">
                                    <legend className="px-2 font-medium">{review.review_form.title}</legend>
                                    <p className="text-sm text-muted-foreground">
                                        Your answers are visible to the editorial team.
                                    </p>
                                    {review.review_form.questions.map((question, index) => {
                                        const key = `q${index}`;
                                        const error = form.errors[`form_answers.${key}`];
                                        return (
                                            <label className="grid gap-2 text-sm" key={key}>
                                                {question.prompt}
                                                {question.required ? ' *' : ''}
                                                <textarea
                                                    className="rounded-md border bg-background p-3"
                                                    rows={3}
                                                    maxLength={4000}
                                                    required={question.required}
                                                    value={form.data.form_answers[key] ?? ''}
                                                    onChange={(event) =>
                                                        form.setData(`form_answers.${key}`, event.target.value)
                                                    }
                                                    aria-invalid={!!error}
                                                />
                                                {error && (
                                                    <span role="alert" className="text-destructive">
                                                        {error}
                                                    </span>
                                                )}
                                            </label>
                                        );
                                    })}
                                    {form.errors.form_answers && (
                                        <p role="alert" className="text-sm text-destructive">
                                            {form.errors.form_answers}
                                        </p>
                                    )}
                                </fieldset>
                            )}
                            <label className="grid gap-2 text-sm">
                                Recommendation
                                <select
                                    className="rounded-md border bg-background px-3 py-2"
                                    required
                                    value={form.data.recommendation}
                                    onChange={(event) => form.setData('recommendation', event.target.value)}
                                >
                                    <option value="">Select recommendation</option>
                                    <option value="accept">Accept</option>
                                    <option value="minor_revision">Minor revision</option>
                                    <option value="major_revision">Major revision</option>
                                    <option value="reject">Reject</option>
                                </select>
                                {form.errors.recommendation && (
                                    <span className="text-destructive" role="alert">
                                        {form.errors.recommendation}
                                    </span>
                                )}
                            </label>
                            <div className="grid gap-4 sm:grid-cols-2">
                                {ratings.map(([key, label]) => (
                                    <AccountField
                                        key={key}
                                        label={label}
                                        type="number"
                                        min={1}
                                        max={10}
                                        required
                                        value={String(form.data[key])}
                                        onChange={(event) => form.setData(key, event.target.value)}
                                        error={form.errors[key]}
                                    />
                                ))}
                            </div>
                            <label className="grid gap-2 text-sm">
                                Comments for the author
                                <textarea
                                    className="rounded-md border bg-background p-3"
                                    rows={6}
                                    required
                                    minLength={100}
                                    value={form.data.author_comments}
                                    onChange={(event) => form.setData('author_comments', event.target.value)}
                                />
                                {form.errors.author_comments && (
                                    <span className="text-destructive" role="alert">
                                        {form.errors.author_comments}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Confidential comments for the editor
                                <textarea
                                    className="rounded-md border bg-background p-3"
                                    rows={5}
                                    value={form.data.confidential_comments}
                                    onChange={(event) => form.setData('confidential_comments', event.target.value)}
                                />
                            </label>
                            <AccountField
                                type="file"
                                accept=".pdf"
                                label="Annotated PDF (optional)"
                                onChange={(event) =>
                                    form.setData('annotated_file', event.currentTarget.files?.[0] ?? null)
                                }
                                error={form.errors.annotated_file}
                            />
                            <div className="flex flex-wrap gap-4">
                                <Button type="submit" disabled={form.processing}>
                                    Submit review
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={form.processing}
                                    onClick={() => form.post(`${path}/save-draft`, { preserveScroll: true })}
                                >
                                    Save draft
                                </Button>
                            </div>
                            {form.recentlySuccessful && <p role="status">Draft saved.</p>}
                        </form>
                        <Form
                            action={`${path}/request-extension`}
                            method="post"
                            className="mt-10 grid gap-4 border-t pt-8"
                        >
                            {({ processing, errors }) => (
                                <>
                                    <h2 className="font-serif text-3xl">Request an extension</h2>
                                    {review.extension_requested && (
                                        <p role="status">Extension request sent to the editor.</p>
                                    )}
                                    <AccountField
                                        name="new_due_date"
                                        label="Requested due date"
                                        type="date"
                                        required
                                        error={errors.new_due_date}
                                    />
                                    <AccountField
                                        name="reason"
                                        label="Reason"
                                        minLength={20}
                                        maxLength={500}
                                        required
                                        error={errors.reason}
                                    />
                                    <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                                        Request extension
                                    </Button>
                                </>
                            )}
                        </Form>
                    </>
                )}
                {review.status === 'completed' && (
                    <div className="mt-8 space-y-4">
                        <h2 className="font-serif text-3xl">Submitted report</h2>
                        {review.review_form && (
                            <ReviewFormAnswers form={review.review_form} answers={review.form_answers} />
                        )}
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
                    </div>
                )}
            </div>
        </JournalLayout>
    );
}
