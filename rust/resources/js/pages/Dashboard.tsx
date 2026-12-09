import { Form, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout from '@/layouts/JournalLayout';

export default function Dashboard({ name, role }: { name: string; role: string }) {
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
                    {role === 'reviewer' && (
                        <Link href="/reviewer/reviews" className="mb-5 block underline">
                            My reviews
                        </Link>
                    )}
                    {[
                        'super_admin',
                        'managing_editor',
                        'editor_in_chief',
                        'associate_editor',
                        'language_editor',
                    ].includes(role) && (
                        <Link href="/editor" className="mb-5 block underline">
                            Editorial manuscripts
                        </Link>
                    )}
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
