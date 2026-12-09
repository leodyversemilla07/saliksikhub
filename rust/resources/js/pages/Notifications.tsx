import { Form, Link } from '@inertiajs/react';
import { Bell } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation } from '@/layouts/JournalLayout';

type Notice = {
    id: string;
    title: string;
    message: string;
    time: string | null;
    read: boolean;
    actionUrl: string | null;
    actionLabel: string;
};

export default function Notifications({
    notifications,
    unreadCount,
    page,
    lastPage,
}: {
    notifications: Notice[];
    unreadCount: number;
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={null} title="Notifications">
            <Link href="/dashboard" className="text-sm underline">
                Dashboard
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <div className="flex flex-wrap items-center gap-4">
                    <h1 className="font-serif text-5xl">Notifications</h1>
                    {unreadCount > 0 && <Badge variant="secondary">{unreadCount} unread</Badge>}
                </div>
                {unreadCount > 0 && (
                    <Form action="/api/notifications/read-all" method="post">
                        {({ processing }) => (
                            <Button type="submit" variant="outline" disabled={processing}>
                                Mark all as read
                            </Button>
                        )}
                    </Form>
                )}
            </div>
            {!notifications.length && (
                <div className="grid max-w-2xl justify-items-start gap-3 rounded-md border p-6 text-muted-foreground">
                    <Bell aria-hidden className="size-5" />
                    <p>No notifications on this page.</p>
                </div>
            )}
            <div className="grid max-w-3xl gap-4">
                {notifications.map((notice) => (
                    <Card key={notice.id} className={notice.read ? undefined : 'border-primary/50'}>
                        <CardHeader>
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <CardTitle>{notice.title}</CardTitle>
                                {!notice.read && <Badge variant="outline">Unread</Badge>}
                            </div>
                            {notice.time && (
                                <time className="text-sm text-muted-foreground" dateTime={notice.time}>
                                    {notice.time.slice(0, 10)}
                                </time>
                            )}
                        </CardHeader>
                        <CardContent className="grid gap-4">
                            <p>{notice.message}</p>
                            <div className="flex flex-wrap items-center gap-2">
                                {notice.actionUrl && (
                                    <Form action={`/notifications/${notice.id}/open`} method="post">
                                        {({ processing }) => (
                                            <Button type="submit" size="sm" disabled={processing}>
                                                {notice.actionLabel}
                                            </Button>
                                        )}
                                    </Form>
                                )}
                                {!notice.read && (
                                    <Form action={`/api/notifications/${notice.id}/read`} method="post">
                                        {({ processing }) => (
                                            <Button type="submit" variant="ghost" size="sm" disabled={processing}>
                                                Mark as read
                                            </Button>
                                        )}
                                    </Form>
                                )}
                            </div>
                        </CardContent>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/notifications?page=${next}`} />
        </JournalLayout>
    );
}
