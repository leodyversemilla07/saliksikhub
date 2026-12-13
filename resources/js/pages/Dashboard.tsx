import { Form, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout from '@/layouts/JournalLayout';

export default function Dashboard({
    name,
    role,
    administersJournal,
    editsJournal,
    reviewsJournal,
    unreadNotifications,
}: {
    name: string;
    role: string;
    administersJournal: boolean;
    editsJournal: boolean;
    reviewsJournal: boolean;
    unreadNotifications: number;
}) {
    return (
        <JournalLayout journal={null} title="Dashboard">
            <h1 className="mb-8 font-serif text-5xl">Dashboard</h1>
            <Card className="max-w-md">
                <CardHeader>
                    <CardTitle>{name}</CardTitle>
                </CardHeader>
                <CardContent>
                    <p className="mb-5 capitalize text-muted-foreground">{role.replaceAll('_', ' ')}</p>
                    {role === 'author' && (
                        <Link href="/author" className="mb-5 block underline">
                            My submissions
                        </Link>
                    )}
                    {reviewsJournal && (
                        <Link href="/reviewer/reviews" className="mb-5 block underline">
                            My reviews
                        </Link>
                    )}
                    {editsJournal && (
                        <Link href="/editor" className="mb-5 block underline">
                            Editorial manuscripts
                        </Link>
                    )}
                    {administersJournal && (
                        <Link href="/admin" className="mb-5 block underline">
                            Journal administration
                        </Link>
                    )}
                    <Link href="/notifications" className="mb-5 block underline">
                        Notifications{unreadNotifications > 0 ? ` (${unreadNotifications} unread)` : ''}
                    </Link>
                    <Link href="/payments" className="mb-5 block underline">
                        Payment history
                    </Link>
                    <Link href="/my/subscriptions" className="mb-5 block underline">
                        My subscriptions
                    </Link>
                    <Link href="/profile" className="mb-5 block underline">
                        Profile
                    </Link>
                    <Form action="/logout" method="post">
                        <Button variant="outline" type="submit">
                            Sign out
                        </Button>
                    </Form>
                </CardContent>
            </Card>
        </JournalLayout>
    );
}
