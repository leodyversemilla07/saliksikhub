import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { ImageUpload, StatusField } from '@/components/AdminCatalogFields';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';
import type { Institution } from './AdminInstitutions';

export default function AdminInstitution({ institution }: { institution: Institution | null }) {
    const path = institution ? `/admin/institutions/${institution.id}` : '/admin/institutions';
    const title = institution ? 'Edit institution' : 'Add institution';
    return (
        <JournalLayout journal={null} title={title}>
            <Link href="/admin/institutions" className="text-sm underline">
                Institutions
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">{title}</h1>
            <div className="grid max-w-2xl gap-8">
                <Form action={path} method={institution ? 'put' : 'post'} className="grid gap-4">
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="name"
                                label="Institution name"
                                maxLength={255}
                                required
                                defaultValue={institution?.name}
                                error={errors.name}
                            />
                            <AccountField
                                name="abbreviation"
                                label="Abbreviation"
                                maxLength={50}
                                defaultValue={institution?.abbreviation ?? ''}
                                error={errors.abbreviation}
                            />
                            <AccountField
                                name="domain"
                                label="Domain"
                                placeholder="journals.example.org"
                                defaultValue={institution?.domain ?? ''}
                                error={errors.domain}
                            />
                            <AccountField
                                name="address"
                                label="Address"
                                maxLength={500}
                                defaultValue={institution?.address ?? ''}
                                error={errors.address}
                            />
                            <AccountField
                                name="contact_email"
                                label="Contact email"
                                type="email"
                                defaultValue={institution?.contact_email ?? ''}
                                error={errors.contact_email}
                            />
                            <AccountField
                                name="website"
                                label="Website"
                                type="url"
                                defaultValue={institution?.website ?? ''}
                                error={errors.website}
                            />
                            <StatusField active={institution?.is_active} />
                            <Button type="submit" disabled={processing} className="w-fit">
                                Save institution
                            </Button>
                        </>
                    )}
                </Form>
                {institution && (
                    <>
                        <section className="border-t pt-6">
                            <ImageUpload
                                path={`${path}/logo`}
                                label="Institution logo (up to 2 MB)"
                                buttonLabel="Upload logo"
                            />
                        </section>
                        <Form
                            action={path}
                            method="delete"
                            onBefore={() => window.confirm('Delete this institution?')}
                            className="border-t pt-6"
                        >
                            {({ processing }) => (
                                <Button type="submit" variant="destructive" disabled={processing}>
                                    Delete institution
                                </Button>
                            )}
                        </Form>
                    </>
                )}
            </div>
        </JournalLayout>
    );
}
