import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function Reviews({
    journal,
    reviews,
    history,
    page,
    lastPage,
}: {
    journal: Journal;
    reviews: {
        id: number;
        title: string;
        status: string;
        review_round: number;
        response_due_date: string | null;
        due_date: string | null;
    }[];
    history: boolean;
    page: number;
    lastPage: number;
}) {
    const path = history ? '/reviewer/reviews/history' : '/reviewer/reviews';
    const title = history ? 'Review history' : 'My reviews';

    return (
        <JournalLayout journal={journal} title={title}>
            <div className="mb-8 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">{title}</h1>
                <Link href={history ? '/reviewer/reviews' : '/reviewer/reviews/history'} className="text-sm underline">
                    {history ? 'Active reviews' : 'Review history'}
                </Link>
            </div>
            {!reviews.length && <p className="text-muted-foreground">No reviews on this page.</p>}
            <div className="grid gap-4">
                {reviews.map((review) => (
                    <Card key={review.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link className="hover:underline" href={`/reviewer/reviews/${review.id}`}>
                                    {review.title}
                                </Link>
                            </CardTitle>
                            <p className="flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
                                <Badge variant="secondary" className="capitalize">
                                    {review.status.replaceAll('_', ' ')}
                                </Badge>
                                <span>Round {review.review_round}</span>
                                {review.status === 'invited' && review.response_due_date && (
                                    <time dateTime={review.response_due_date}>
                                        Respond by {review.response_due_date.slice(0, 10)} (UTC)
                                    </time>
                                )}
                                {review.due_date && (
                                    <time dateTime={review.due_date}>
                                        Report due {review.due_date.slice(0, 10)} (UTC)
                                    </time>
                                )}
                            </p>
                        </CardHeader>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `${path}?page=${next}`} />
        </JournalLayout>
    );
}
