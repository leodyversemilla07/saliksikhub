import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

type AssignedReview = {
    id: number;
    name: string;
    status: string;
    review_round: number;
    recommendation: string | null;
    author_comments: string | null;
    confidential_comments: string | null;
    due_date: string | null;
    extension_reason: string | null;
};

export default function ReviewAssignments({
    journal,
    manuscript,
    reviewers,
    reviews,
    canAssign,
}: {
    journal: Journal;
    manuscript: { id: number; title: string };
    reviewers: { id: number; name: string }[];
    reviews: AssignedReview[];
    canAssign: boolean;
}) {
    const url = `/editor/manuscripts/${manuscript.id}`;

    return (
        <JournalLayout journal={journal} title="Peer reviews">
            <Link href={url} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Peer reviews</h1>
            {canAssign && reviewers.length > 0 && (
                <Form action={`${url}/assign-reviewers`} method="post" className="mb-10 grid max-w-xl gap-5">
                    {({ processing, errors }) => (
                        <>
                            <fieldset className="grid gap-3 rounded-md border p-4">
                                <legend className="px-2 font-semibold">Assign reviewers</legend>
                                {reviewers.map((reviewer) => (
                                    <label className="flex items-center gap-2 text-sm" key={reviewer.id}>
                                        <input type="checkbox" name="reviewer_ids[]" value={reviewer.id} />{' '}
                                        {reviewer.name}
                                    </label>
                                ))}
                                {errors.reviewer_ids && (
                                    <span role="alert" className="text-destructive">
                                        {errors.reviewer_ids}
                                    </span>
                                )}
                            </fieldset>
                            <AccountField
                                label="Round"
                                name="review_round"
                                type="number"
                                min={1}
                                max={100}
                                defaultValue="1"
                                required
                                error={errors.review_round}
                            />
                            <AccountField
                                label="Due date"
                                name="due_date"
                                type="date"
                                required
                                error={errors.due_date}
                            />
                            <Button type="submit" disabled={processing} className="w-fit">
                                Assign reviewers
                            </Button>
                        </>
                    )}
                </Form>
            )}
            {canAssign && reviewers.length === 0 && (
                <p className="mb-6 text-muted-foreground">No eligible reviewers are registered in this journal.</p>
            )}
            {reviews.length === 0 && <p className="text-muted-foreground">No reviews have been assigned.</p>}
            <div className="grid max-w-3xl gap-4">
                {reviews.map((review) => (
                    <Card key={review.id}>
                        <CardHeader>
                            <CardTitle>{review.name}</CardTitle>
                            <div className="flex flex-wrap items-center gap-4 text-sm text-muted-foreground">
                                <Badge variant="secondary" className="capitalize">
                                    {review.status.replaceAll('_', ' ')}
                                </Badge>
                                <span>Round {review.review_round}</span>
                                {review.due_date && (
                                    <time dateTime={review.due_date}>Due {review.due_date.slice(0, 10)}</time>
                                )}
                            </div>
                        </CardHeader>
                        {(review.status === 'completed' || review.extension_reason) && (
                            <CardContent className="space-y-4 text-sm">
                                {review.extension_reason && (
                                    <p>
                                        <strong>Extension request </strong>
                                        {review.extension_reason}
                                    </p>
                                )}
                                {review.status === 'completed' && (
                                    <>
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
                        )}
                    </Card>
                ))}
            </div>
        </JournalLayout>
    );
}
